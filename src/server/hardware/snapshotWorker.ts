import { probeLinuxPowerSnapshot } from "./linuxProbe";

process.stdout.write(JSON.stringify(probeLinuxPowerSnapshot()));
