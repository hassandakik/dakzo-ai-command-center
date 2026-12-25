// Prints the settings of the copy that is tested on Windows: the real ones, with the window open to the Edge driver on
// this computer. WebView2 took no such request from the environment on GitHub's machine. The installer never uses this.
// Usage: node tests/e2e/windows-config.mjs > file; npx tauri build --debug --no-bundle --config file
import {readFileSync} from 'node:fs';
const {app:{windows}}=JSON.parse(readFileSync(new URL('../../src-tauri/tauri.conf.json',import.meta.url),'utf8'));
// The first two are the ones the window library sets by itself when nothing is given.
const additionalBrowserArgs='--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required --remote-debugging-port=9222';
console.log(JSON.stringify({app:{windows:windows.map(w=>({...w,additionalBrowserArgs}))}}));
