import { spawn } from 'node:child_process';
import fs from 'node:fs/promises';

const [pidFile, heartbeatFile] = process.argv.slice(2);
const script = `const fs=require('node:fs'); const file=process.argv[1]; setInterval(() => fs.appendFileSync(file, Date.now()+'\\n'), 40);`;
const descendant = spawn(process.execPath, ['-e', script, heartbeatFile], { stdio: 'ignore', windowsHide: true });
await fs.writeFile(pidFile, JSON.stringify({ parent: process.pid, descendant: descendant.pid }));
setInterval(() => {}, 1000);
