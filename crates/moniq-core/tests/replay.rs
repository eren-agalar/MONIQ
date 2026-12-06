//! Replay testi: bu makinede `moniq-probe --record 20 --interval 250` ile alınmış gerçek okumalar
//! (disk seri numaraları yer tutucuya çevrildi) donanımsız olarak motordan geçirilir.
//! Beklenen değerler kayıttan bağımsız hesaplanır; motorun min/max/ortalama, eskime ve
//! "bir sensör, tek okuma" kuralları gerçek veri dağılımıyla doğrulanır.

use moniq_core::engine::Engine;
use moniq_core::providers::replay::{Recording, ReplayProvider};
use moniq_model::Inventory;

fn recording() -> Recording {
    serde_json::from_str(include_str!("fixtures/recording.json")).expect("kayıt okunamadı")
}

fn run(rec: &Recording) -> Engine {
    let mut e = Engine::new(&Inventory::default(), vec![Box::new(ReplayProvider::new(rec.clone()))]);
    for _ in 0..rec.ticks.len() {
        e.tick();
    }
    e
}

#[test]
fn kayit_gecerli() {
    let rec = recording();
    assert!(rec.descriptors.len() > 50, "kayıtta yeterli sensör yok");
    assert_eq!(rec.ticks.len(), 20);
    assert!(rec.ticks.iter().all(|r| r.len() == rec.descriptors.len()));
}

#[test]
fn istatistikler_kayittan_hesaplananla_ayni() {
    let rec = recording();
    let e = run(&rec);
    assert_eq!(e.sensors().count(), rec.descriptors.len(), "her kayıtlı sensör yayınlanmalı");
    for (i, d) in rec.descriptors.iter().enumerate() {
        let vals: Vec<f64> = rec.ticks.iter().filter_map(|r| r[i]).filter(|v| v.is_finite()).collect();
        let s = e.sensors().find(|s| s.desc.id == d.id).expect("sensör yok");
        assert_eq!(s.owner, "replay");
        if vals.is_empty() {
            assert!(s.value.is_none() && s.stats.is_none(), "{}: değer uydurulmamalı", d.id);
            continue;
        }
        let st = s.stats.expect("istatistik yok");
        let min = vals.iter().copied().fold(f64::INFINITY, f64::min);
        let max = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let avg = vals.iter().sum::<f64>() / vals.len() as f64;
        assert_eq!((st.min, st.max), (min, max), "{}", d.id);
        assert!((st.avg() - avg).abs() <= 1e-9 * avg.abs().max(1.0), "{}: {} != {avg}", d.id, st.avg());
        assert_eq!(s.value, vals.last().copied(), "{}", d.id);
    }
    let a = e.audit();
    assert_eq!((a.ticks, a.foreign, a.duplicates), (20, 0, 0));
}

#[test]
fn okunamayan_tik_eski_deger_olarak_isaretlenir() {
    let mut rec = recording();
    // İlk sensörün son iki okuması kaybolmuş gibi.
    let n = rec.ticks.len();
    rec.ticks[n - 1][0] = None;
    rec.ticks[n - 2][0] = None;
    let expected_last = rec.ticks[n - 3][0];
    let e = run(&rec);
    let s = e.sensors().find(|s| s.desc.id == rec.descriptors[0].id).unwrap();
    assert!(s.stale, "okunamayan son tikten sonra değer eskimiş olmalı");
    assert_eq!(s.value, expected_last);
    assert!(s.last_error.is_some());
}

#[test]
fn sifirlama_son_gecerli_degerden_baslar() {
    let rec = recording();
    let mut e = run(&rec);
    e.reset_stats();
    for s in e.sensors() {
        if let (Some(v), Some(st)) = (s.value, s.stats) {
            assert_eq!((st.min, st.max, st.avg()), (v, v, v), "{}", s.desc.id);
        }
    }
}
