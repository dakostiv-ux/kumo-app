const fs = require('fs');
const src = 'apps/app/target/release/bundle/nsis/Kumo app_1.0.0_x64-setup.exe';
const dest1 = 'apps/frontend/src/public/KumoApp-Setup.exe';
const dest2 = 'apps/frontend/src/public/KumoApp-Beta-Setup.exe';

fs.copyFileSync(src, dest1);
fs.copyFileSync(src, dest2);

for (const dest of [dest1, dest2]) {
  const buf = fs.readFileSync(dest);
  console.log(dest, 'Header:', buf.slice(0, 2).toString(), 'Size:', buf.length);
}
