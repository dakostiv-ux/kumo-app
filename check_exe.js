const fs = require('fs');
const file = 'apps/app/target/release/bundle/nsis/Kumo app_1.0.0_x64-setup.exe';
const buf = fs.readFileSync(file);
console.log('Header:', buf.slice(0, 2).toString());
console.log('Size:', buf.length);
