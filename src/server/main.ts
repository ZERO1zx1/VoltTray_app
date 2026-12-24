import express from "express";
import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { createServer as createViteServer } from "vite";
import { detectHostEnvironment, type LinuxPowerSnapshot } from "./hardware/linuxProbe";
import {
  detectLinuxCapabilities,
  executeLinuxHardwareAction,
  type HardwareActionRequest,
} from "./hardware/linuxControls";
import { LocalDiskStore } from "./persistence/localStore";
import { listenLocalOnly } from "./http/listen";

const PORT = Number(process.env.PORT) || 3000;
const isProd = process.env.NODE_ENV === "production";

function getLinuxAutostartFile(): string {
  const configBase =
    process.env.XDG_CONFIG_HOME || path.join(os.homedir(), ".config");
  return path.join(configBase, "autostart", "volttray.desktop");
}

const tsxLoader = createRequire(import.meta.url).resolve("tsx");
const serverEntry = fileURLToPath(import.meta.url);
const probeEntry = fileURLToPath(new URL("./hardware/snapshotWorker.ts", import.meta.url));
const execFileAsync = promisify(execFile);

let pendingSnapshot: Promise<LinuxPowerSnapshot> | undefined;
function readHardwareSnapshot(): Promise<LinuxPowerSnapshot> {
  pendingSnapshot ??= execFileAsync(
    process.execPath,
    ["--import", tsxLoader, probeEntry],
    { timeout: 15_000 },
  )
    .then(({ stdout }) => JSON.parse(stdout) as LinuxPowerSnapshot)
    .finally(() => {
      pendingSnapshot = undefined;
    });
  return pendingSnapshot;
}

function desktopString(value: string): string {
  return value.replaceAll("\\", "\\\\").replaceAll("\n", "\\n").replaceAll("\r", "\\r");
}

function desktopExecArg(value: string): string {
  const quoted = value.replace(/[\\"$`]/g, "\\$&").replaceAll("%", "%%");
  return desktopString(`"${quoted}"`);
}

async function startServer() {
  const app = express();
  app.use(express.json({ limit: "64kb" }));

  const store = new LocalDiskStore();

  app.get("/api/health", (_req, res) => {
    const host = detectHostEnvironment();
    const capabilities = detectLinuxCapabilities();
    res.json({
      ok: true,
      mode: "local_only",
      host,
      capabilities,
    });
  });

  app.get("/api/local/bootstrap", async (_req, res, next) => {
    const host = detectHostEnvironment();
    const snapshot = await readHardwareSnapshot().catch((error: unknown) => {
      next(error);
      return null;
    });
    if (!snapshot) return;
    const persisted = store.loadState();
    const autostartPath = getLinuxAutostartFile();
    const autostartEnabled =
      process.platform === "linux"
        ? fs.existsSync(autostartPath)
        : persisted.settings.launchAtLogin;

    res.json({
      mode: "local_only",
      os: host.os,
      chargerConnected: snapshot.chargerConnected,
      autostartEnabled,
      settings: persisted.settings,
      devices: snapshot.devices,
      probedHardwareCount: snapshot.devices.length,
    });
  });

  const streamClients = new Map<express.Response, string>();
  let streamTimer: ReturnType<typeof setInterval> | undefined;
  let publishing = false;

  const publishSnapshot = async () => {
    if (publishing || streamClients.size === 0) return;
    publishing = true;
    try {
      const snapshot = await readHardwareSnapshot();
      const payload = JSON.stringify({
        mode: "local_only",
        chargerConnected: snapshot.chargerConnected,
        devices: snapshot.devices,
        probedHardwareCount: snapshot.devices.length,
      });
      for (const [client, previous] of streamClients) {
        if (payload === previous) continue;
        // Skip stalled readers until the socket drains.
        if (client.writableNeedDrain) continue;
        streamClients.set(client, payload);
        client.write(`data: ${payload}\n\n`);
      }
    } catch {
      for (const client of streamClients.keys()) client.end();
    } finally {
      publishing = false;
    }
  };

  app.get("/api/local/stream", (_req, res) => {
    res.writeHead(200, {
      "Content-Type": "text/event-stream",
      "Cache-Control": "no-cache, no-transform",
      Connection: "keep-alive",
    });
    res.flushHeaders();
    streamClients.set(res, "");
    res.on("close", () => {
      streamClients.delete(res);
      if (streamClients.size === 0) {
        clearInterval(streamTimer);
        streamTimer = undefined;
      }
    });
    streamTimer ??= setInterval(() => void publishSnapshot(), 2000);
    void publishSnapshot();
  });

  app.post("/api/local/autostart", (req, res) => {
    const enabled: unknown = req.body?.enabled;
    if (typeof enabled !== "boolean") {
      res.status(400).json({ ok: false, error: "enabled must be a boolean" });
      return;
    }

    if (process.platform === "linux") {
      const file = getLinuxAutostartFile();
      if (enabled) {
        fs.mkdirSync(path.dirname(file), { recursive: true });
        const command = [
          "/usr/bin/env",
          `NODE_ENV=${isProd ? "production" : "development"}`,
          `PORT=${PORT}`,
          process.execPath,
          "--import",
          tsxLoader,
          serverEntry,
        ]
          .map(desktopExecArg)
          .join(" ");
        const desktopEntry = [
          "[Desktop Entry]",
          "Type=Application",
          "Name=VoltTray",
          "Comment=Local Battery & Charger Monitor",
          `Exec=${command}`,
          `Path=${desktopString(process.cwd())}`,
          "Terminal=false",
          "X-GNOME-Autostart-enabled=true",
          "Categories=Utility;System;",
          "",
        ].join("\n");
        fs.writeFileSync(file, desktopEntry, "utf8");
      } else {
        fs.rmSync(file, { force: true });
      }
    } else {
      store.saveState({ settings: { ...store.loadState().settings, launchAtLogin: enabled } });
    }

    res.json({ ok: true, enabled });
  });

  app.post("/api/local/action", (req, res) => {
    const body = (req.body ?? {}) as HardwareActionRequest;
    const result = executeLinuxHardwareAction(body);
    res.json(result);
  });

  app.post("/api/local/state", (req, res) => {
    const body = req.body ?? {};
    if (body.settings && typeof body.settings === "object") {
      store.saveState({ settings: body.settings });
    }
    res.json({ ok: true });
  });

  if (!isProd) {
    const vite = await createViteServer({
      server: { middlewareMode: true },
      appType: "spa",
    });
    app.use(vite.middlewares);
  } else {
    const distDir = path.resolve(process.cwd(), "dist");
    app.use(express.static(distDir));
    app.get("/*splat", (_req, res) => {
      res.sendFile(path.join(distDir, "index.html"));
    });
  }

  listenLocalOnly(app, PORT, () => {
    console.log(`VoltTray local server listening on http://127.0.0.1:${PORT}`);
  });
}

startServer().catch((err) => {
  console.error("Failed to start VoltTray local server:", err);
  process.exit(1);
});
