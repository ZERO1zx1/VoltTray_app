import express from "express";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { createServer as createViteServer } from "vite";
import {
  detectHostEnvironment,
  probeLinuxPowerSnapshot,
} from "./hardware/linuxProbe";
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

  app.get("/api/local/bootstrap", (_req, res) => {
    const persisted = store.loadState();
    const host = detectHostEnvironment();
    const snapshot = probeLinuxPowerSnapshot();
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

  app.get("/api/local/stream", (req, res) => {
    res.writeHead(200, {
      "Content-Type": "text/event-stream",
      "Cache-Control": "no-cache, no-transform",
      Connection: "keep-alive",
    });

    let lastJson = "";
    const emitSnapshot = () => {
      const snapshot = probeLinuxPowerSnapshot();
      const payload = JSON.stringify({
        mode: "local_only",
        chargerConnected: snapshot.chargerConnected,
        devices: snapshot.devices,
        probedHardwareCount: snapshot.devices.length,
      });
      if (payload !== lastJson) {
        lastJson = payload;
        res.write(`data: ${payload}\n\n`);
      }
    };

    emitSnapshot();
    const timer = setInterval(emitSnapshot, 2000);
    req.on("close", () => {
      clearInterval(timer);
    });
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
        const command = [process.execPath, "--import", tsxLoader, serverEntry]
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
    app.get("*", (_req, res) => {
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
