// Yalnızca geliştirme: tarayıcı önizlemesinin gerçek servise bağlanabilmesi için Vite sunucusunda
// çalışan köprü. Servisin named pipe'ına bağlanır (Node `net`), olayları SSE ile tarayıcıya iletir.
// Uygulamada (Tauri) bu dosya kullanılmaz; orada aynı işi Rust kabuğu yapar. Sahte veri üretmez.

import net from "node:net";
import type { IncomingMessage, ServerResponse } from "node:http";
import type { Plugin } from "vite";

const PIPE = "\\\\.\\pipe\\MONIQ";
const PROTOCOL = 4; // crates/moniq-ipc PROTOCOL ile aynı olmalı

class PipeClient {
  private buf = Buffer.alloc(0);
  private waiters: ((v: unknown) => void)[] = [];
  private failers: ((e: Error) => void)[] = [];
  private constructor(private sock: net.Socket) {
    sock.on("data", (d) => this.onData(d));
    const fail = (e: Error) => {
      this.failers.forEach((f) => f(e));
      this.waiters = [];
      this.failers = [];
    };
    sock.on("error", fail);
    sock.on("close", () => fail(new Error("servis bağlantısı kapandı")));
  }

  static connect(): Promise<PipeClient> {
    return new Promise((resolve, reject) => {
      const s = net.connect(PIPE, () => resolve(new PipeClient(s)));
      s.once("error", reject);
    });
  }

  private onData(d: Buffer) {
    this.buf = Buffer.concat([this.buf, d]);
    while (this.buf.length >= 4) {
      const n = this.buf.readUInt32LE(0);
      if (this.buf.length < 4 + n) return;
      const msg = JSON.parse(this.buf.subarray(4, 4 + n).toString("utf8"));
      this.buf = this.buf.subarray(4 + n);
      this.failers.shift();
      this.waiters.shift()?.(msg);
    }
  }

  call(req: object): Promise<any> {
    return new Promise((resolve, reject) => {
      const body = Buffer.from(JSON.stringify(req), "utf8");
      const head = Buffer.alloc(4);
      head.writeUInt32LE(body.length);
      this.waiters.push((m: any) => (m.type === "error" ? reject(new Error(m.message)) : resolve(m)));
      this.failers.push(reject);
      this.sock.write(Buffer.concat([head, body]));
    });
  }

  close() {
    this.sock.destroy();
  }
}

export function serviceBridge(): Plugin {
  const clients = new Set<ServerResponse>();
  let link: object = { state: "connecting" };
  let snapshot: any = null;
  let stopped = false;

  const send = (res: ServerResponse, event: string, data: unknown) => res.write(`event: ${event}\ndata: ${JSON.stringify(data)}\n\n`);
  const broadcast = (event: string, data: unknown) => clients.forEach((c) => send(c, event, data));
  const setLink = (l: object) => {
    link = l;
    broadcast("link", l);
  };

  async function loop() {
    while (!stopped) {
      let c: PipeClient | null = null;
      try {
        c = await PipeClient.connect();
        const w = await c.call({ type: "hello", protocol: PROTOCOL });
        setLink({ state: "connected", service_version: w.service_version });
        const snapMsg = await c.call({ type: "snapshot" });
        snapshot = { ...snapMsg };
        delete snapshot.type;
        broadcast("snapshot", snapshot);
        while (!stopped) {
          const u = await c.call({ type: "next", after_tick: snapshot.tick, timeout_ms: 5000 });
          if (u.epoch !== snapshot.epoch) break; // servis yeniden başladı
          for (const [i, s] of u.changed) if (snapshot.sensors[i]) snapshot.sensors[i].sample = s;
          if (u.providers) snapshot.providers = u.providers;
          snapshot.tick = u.tick;
          snapshot.uptime_s = u.uptime_s;
          delete u.type;
          broadcast("update", u);
        }
      } catch (e) {
        const err = e as NodeJS.ErrnoException;
        setLink({ state: "disconnected", error: err.code === "ENOENT" ? "servis çalışmıyor (pipe bulunamadı)." : err.message });
        await new Promise((r) => setTimeout(r, 2000));
      } finally {
        c?.close();
      }
    }
  }

  return {
    name: "moniq-service-bridge",
    apply: "serve",
    configureServer(server) {
      void loop();
      server.httpServer?.once("close", () => (stopped = true));
      server.middlewares.use("/__moniq/events", (_req: IncomingMessage, res: ServerResponse) => {
        res.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-cache", Connection: "keep-alive" });
        clients.add(res);
        send(res, "link", link);
        if (snapshot) send(res, "snapshot", snapshot);
        res.on("close", () => clients.delete(res));
      });
      server.middlewares.use("/__moniq/history", async (req: IncomingMessage, res: ServerResponse) => {
        const q = new URL(req.url ?? "", "http://x").searchParams;
        let c: PipeClient | null = null;
        try {
          c = await PipeClient.connect();
          await c.call({ type: "hello", protocol: PROTOCOL });
          const h = await c.call({ type: "history", index: Number(q.get("index")), samples: Number(q.get("samples") ?? 60) });
          res.setHeader("Content-Type", "application/json");
          res.end(JSON.stringify({ interval_ms: h.interval_ms, values: h.values }));
        } catch (e) {
          res.statusCode = 502;
          res.end((e as Error).message);
        } finally {
          c?.close();
        }
      });
      server.middlewares.use("/__moniq/config", async (req: IncomingMessage, res: ServerResponse) => {
        let c: PipeClient | null = null;
        try {
          let request: object = { type: "get_config" };
          if (req.method === "POST") {
            let body = "";
            for await (const chunk of req) body += chunk;
            request = { type: "set_config", config: JSON.parse(body) };
          }
          c = await PipeClient.connect();
          await c.call({ type: "hello", protocol: PROTOCOL });
          const r = await c.call(request);
          res.setHeader("Content-Type", "application/json");
          res.end(JSON.stringify({ config: r.config, providers: r.providers }));
        } catch (e) {
          res.statusCode = 502;
          res.end((e as Error).message);
        } finally {
          c?.close();
        }
      });
      server.middlewares.use("/__moniq/sysinfo", async (_req: IncomingMessage, res: ServerResponse) => {
        let c: PipeClient | null = null;
        try {
          c = await PipeClient.connect();
          await c.call({ type: "hello", protocol: PROTOCOL });
          const r = await c.call({ type: "system_info" });
          if (r.type !== "system_info") throw new Error(r.message ?? "beklenmeyen yanıt");
          res.setHeader("Content-Type", "application/json");
          const { type: _t, ...info } = r;
          res.end(JSON.stringify(info));
        } catch (e) {
          res.statusCode = 502;
          res.end((e as Error).message);
        } finally {
          c?.close();
        }
      });
      server.middlewares.use("/__moniq/reset", async (req: IncomingMessage, res: ServerResponse) => {
        if (req.method !== "POST") return void ((res.statusCode = 405), res.end());
        let c: PipeClient | null = null;
        try {
          c = await PipeClient.connect();
          await c.call({ type: "hello", protocol: PROTOCOL });
          await c.call({ type: "reset_stats" });
          res.end("ok");
        } catch (e) {
          res.statusCode = 502;
          res.end((e as Error).message);
        } finally {
          c?.close();
        }
      });
    },
  };
}
