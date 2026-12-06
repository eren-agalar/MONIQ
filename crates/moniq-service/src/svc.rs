//! Windows servis denetim yöneticisi (SCM) entegrasyonu.

use crate::{info, warn};
use moniq_ipc::brand;
use std::ffi::OsString;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_service::service::{
    ServiceAccess, ServiceAction, ServiceActionType, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode, ServiceFailureActions,
    ServiceFailureResetPeriod, ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

define_windows_service!(ffi_service_main, service_main);

pub fn dispatch() -> Result<(), String> {
    service_dispatcher::start(brand::SERVICE_NAME, ffi_service_main)
        .map_err(|e| format!("servis olarak başlatılamadı ({e}). Elle denemek için: moniq-service console"))
}

fn status(state: ServiceState, accept: ServiceControlAccept, code: u32) -> ServiceStatus {
    ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: accept,
        exit_code: ServiceExitCode::Win32(code),
        checkpoint: 0,
        wait_hint: Duration::from_secs(10),
        process_id: None,
    }
}

fn service_main(_args: Vec<OsString>) {
    crate::log::init(false);
    let stopper: Arc<Mutex<Option<crate::Stopper>>> = Arc::new(Mutex::new(None));
    let s = stopper.clone();
    let handler = move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            info!("SCM durdurma isteği: {control:?}");
            if let Some(stop) = s.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                stop();
            }
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    };
    let handle = match service_control_handler::register(brand::SERVICE_NAME, handler) {
        Ok(h) => h,
        Err(e) => {
            warn!("denetim işleyicisi kaydedilemedi: {e}");
            return;
        }
    };
    let _ = handle.set_service_status(status(ServiceState::Running, ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN, 0));
    let result = crate::run_host(None, crate::host::REPORT_EVERY, |stop| {
        *stopper.lock().unwrap_or_else(|e| e.into_inner()) = Some(stop);
    });
    let code = match result {
        Ok(()) => 0,
        Err(e) => {
            warn!("servis hatayla durdu: {e}");
            1
        }
    };
    let _ = handle.set_service_status(status(ServiceState::Stopped, ServiceControlAccept::empty(), code));
}

/// Servisi kaydeder. `auto`: Windows açılışında başlar (kurucu bunu kullanır), aksi halde elle.
/// `start`: kayıttan hemen sonra başlatır. Beklenmedik çıkışta SCM servisi 5 sn sonra yeniden başlatır
/// (ilk iki hata; sayaç bir günde sıfırlanır).
pub fn install(auto: bool, start: bool) -> Result<(), String> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)
        .map_err(|e| format!("servis yöneticisine bağlanılamadı (yönetici yetkisi gerekir): {e}"))?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let info = ServiceInfo {
        name: brand::SERVICE_NAME.into(),
        display_name: brand::SERVICE_DISPLAY_NAME.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: if auto { ServiceStartType::AutoStart } else { ServiceStartType::OnDemand },
        error_control: ServiceErrorControl::Normal,
        executable_path: exe.clone(),
        launch_arguments: vec![],
        dependencies: vec![],
        account_name: None, // LocalSystem
        account_password: None,
    };
    let service = manager.create_service(&info, ServiceAccess::CHANGE_CONFIG | ServiceAccess::START).map_err(|e| format!("servis oluşturulamadı: {e}"))?;
    service.set_description(brand::SERVICE_DESCRIPTION).map_err(|e| e.to_string())?;
    let restart = |secs| ServiceAction { action_type: ServiceActionType::Restart, delay: Duration::from_secs(secs) };
    let actions = ServiceFailureActions {
        reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(86_400)),
        reboot_msg: None,
        command: None,
        actions: Some(vec![restart(5), restart(5), ServiceAction { action_type: ServiceActionType::None, delay: Duration::ZERO }]),
    };
    if let Err(e) = service.update_failure_actions(actions).and_then(|_| service.set_failure_actions_on_non_crash_failures(true)) {
        // Kurulum yine de geçerlidir; yalnızca kendiliğinden yeniden başlatma olmaz.
        println!("uyarı: hata sonrası yeniden başlatma ayarlanamadı: {e}");
    }
    let mode = if auto { "Windows ile otomatik" } else { "elle" };
    println!("{} kuruldu ({}), başlatma: {mode}", brand::SERVICE_NAME, exe.display());
    if start {
        service.start::<&str>(&[]).map_err(|e| format!("servis başlatılamadı: {e}"))?;
        println!("{} başlatıldı", brand::SERVICE_NAME);
    } else {
        println!("Başlatmak için: sc start {}", brand::SERVICE_NAME);
    }
    Ok(())
}

pub fn uninstall() -> Result<(), String> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT).map_err(|e| format!("servis yöneticisine bağlanılamadı: {e}"))?;
    let service = manager
        .open_service(brand::SERVICE_NAME, ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE)
        .map_err(|e| format!("servis açılamadı (kurulu değil ya da yetki yok): {e}"))?;
    if service.query_status().map(|s| s.current_state != ServiceState::Stopped).unwrap_or(false) {
        let _ = service.stop();
        for _ in 0..50 {
            if service.query_status().map(|s| s.current_state == ServiceState::Stopped).unwrap_or(true) {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    service.delete().map_err(|e| format!("servis silinemedi: {e}"))?;
    drop(service);
    // Silme, servise açık son tanıtıcı kapanınca tamamlanır; kurucu güncellemede hemen yeniden kurduğu
    // için kayıt gerçekten gidene kadar (en çok 10 sn) beklenir.
    for _ in 0..50 {
        if manager.open_service(brand::SERVICE_NAME, ServiceAccess::QUERY_STATUS).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("{} kaldırıldı", brand::SERVICE_NAME);
    Ok(())
}
