// Setzt Symbol und Versionsangaben in die Windows-exe. Aufruf: node exe_symbol.js <resedit-Modulordner> <exe> <icon.png> <Version>
const fs = require('fs'), path = require('path');
(async () => {
  const [mod, exe, png, ver] = process.argv.slice(2);
  const R = await import('file://' + path.resolve(mod, 'dist/index.js'));
  const pe = R.NtExecutable.from(fs.readFileSync(exe)), res = R.NtExecutableResource.from(pe);
  // ico mit einem PNG (256er-Größe) selbst zusammensetzen
  const P = fs.readFileSync(png), w = P.readUInt32BE(16), h = P.readUInt32BE(20), H = Buffer.alloc(22);
  if (w > 256 || h > 256) throw new Error('icon.png darf höchstens 256 px groß sein');
  H.writeUInt16LE(1, 2); H.writeUInt16LE(1, 4); H[6] = w & 255; H[7] = h & 255; H.writeUInt16LE(1, 10); H.writeUInt16LE(32, 12); H.writeUInt32LE(P.length, 14); H.writeUInt32LE(22, 18);
  const ico = R.Data.IconFile.from(Buffer.concat([H, P]));
  R.Resource.IconGroupEntry.fromEntries(res.entries).forEach((g) => R.Resource.IconGroupEntry.replaceIconsForResource(res.entries, g.id, g.lang, ico.icons.map((i) => i.data)));
  const v = R.Resource.VersionInfo.fromEntries(res.entries)[0], n = ver.split('.').map(Number); while (n.length < 4) n.push(0);
  v.setFileVersion(...n); v.setProductVersion(...n);
  v.getAllLanguagesForStringValues().forEach((l) => v.setStringValues(l, { FileDescription: 'SW Run-Planer', ProductName: 'SW Run-Planer', InternalName: 'SW-Run-Planer', OriginalFilename: 'SW-Run-Planer.exe', FileVersion: ver, ProductVersion: ver, CompanyName: '', LegalCopyright: '' }));
  v.outputToResourceEntries(res.entries); res.outputResource(pe); fs.writeFileSync(exe, Buffer.from(pe.generate()));
})().catch((e) => { console.error(e); process.exit(1); });
