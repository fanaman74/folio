import CFB from 'cfb';

// 1x1 red PNG used as an inline (cid) image.
export const pixel = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==', 'base64');

export function sampleEml({ image = pixel } = {}) {
  const b64 = value => Buffer.from(value).toString('base64').replace(/.{76}/g, '$&\r\n');
  return Buffer.from([
    'From: "Ada Lovelace" <ada@example.com>',
    'To: Charles Babbage <charles@example.com>, team@example.com',
    'Cc: "Mary Somerville" <mary@example.com>',
    'Subject: =?UTF-8?B?' + Buffer.from('Quarterly engine report — Q4').toString('base64') + '?=',
    'Date: Tue, 01 Dec 2026 10:30:00 +0000',
    'Message-ID: <sample-1@example.com>',
    'MIME-Version: 1.0',
    'Content-Type: multipart/mixed; boundary="outer"',
    '',
    '--outer',
    'Content-Type: multipart/related; boundary="related"',
    '',
    '--related',
    'Content-Type: multipart/alternative; boundary="alt"',
    '',
    '--alt',
    'Content-Type: text/plain; charset=utf-8',
    '',
    'Hello Charles, the analytical engine figures are attached.',
    '--alt',
    'Content-Type: text/html; charset=utf-8',
    'Content-Transfer-Encoding: quoted-printable',
    '',
    '<html><head><style>p{color:red}</style><script>alert(1)</script></head><body>',
    '<p style=3D"color:#1a6b3c;background:url(http://tracker.example/x.png)">Hello <b>Charles</b>, the analytical engine figures are attached.</p>',
    '<table border=3D"1"><tr><td>Cogs</td><td>4,096</td></tr></table>',
    '<img src=3D"cid:logo@folio" alt=3D"Logo"><img src=3D"https://tracker.example/pixel.gif" alt=3D"tracker">',
    '<a href=3D"javascript:alert(1)">bad link</a> <a href=3D"https://example.com">good link</a>',
    '</body></html>',
    '--alt--',
    '--related',
    'Content-Type: image/png',
    'Content-Transfer-Encoding: base64',
    'Content-ID: <logo@folio>',
    'Content-Disposition: inline; filename="logo.png"',
    '',
    b64(image),
    '--related--',
    '--outer',
    'Content-Type: text/csv; name="figures.csv"',
    'Content-Transfer-Encoding: base64',
    'Content-Disposition: attachment; filename="figures.csv"',
    '',
    b64('quarter,cogs\nQ4,4096\n'),
    '--outer--',
    '',
  ].join('\r\n'));
}

const utf16 = value => Buffer.from(`${value}\u0000`, 'utf16le');
const prop = (id, type, value) => { const entry = Buffer.alloc(16); entry.writeUInt32LE(((id << 16) | type) >>> 0, 0); entry.writeUInt32LE(6, 4); value(entry); return entry; };
const fileTime = date => BigInt(date.getTime()) * 10000n + 116444736000000000n;

// Builds a minimal Outlook MSG (CFB with MAPI property streams), as Outlook writes it.
export function sampleMsg({ html = true, rtf = false } = {}) {
  const cfb = CFB.utils.cfb_new();
  const add = (path, data) => CFB.utils.cfb_add(cfb, path, data);
  const strings = { '0037': 'Board meeting notes', '0C1A': 'Grace Hopper', '0C1F': 'grace@example.com', '5D01': 'grace@example.com', '0E04': 'Alan Turing', '1000': 'Plain body: the board approved the compiler budget.' };
  const top = Buffer.alloc(32);
  top.writeUInt32LE(1, 8); top.writeUInt32LE(1, 12); top.writeUInt32LE(2, 16); top.writeUInt32LE(1, 20);
  const props = [top, prop(0x0E06, 0x0040, entry => entry.writeBigUInt64LE(fileTime(new Date('2026-11-30T15:45:00Z')), 8))];
  for (const [id, value] of Object.entries(strings)) {
    add(`/__substg1.0_${id}001F`, utf16(value));
    props.push(prop(parseInt(id, 16), 0x001F, entry => entry.writeUInt32LE(utf16(value).length, 8)));
  }
  if (html) {
    const body = Buffer.from('<html><body><h2>Minutes</h2><p>The board <i>approved</i> the compiler budget.</p><img src="cid:chart@folio"></body></html>');
    add('/__substg1.0_10130102', body);
    props.push(prop(0x1013, 0x0102, entry => entry.writeUInt32LE(body.length, 8)));
  }
  if (rtf) {
    // Outlook often keeps HTML only as RTF-encapsulated HTML in PR_RTF_COMPRESSED.
    // The "MELA" header marks an uncompressed payload, which readers must accept.
    const raw = Buffer.from('{\\rtf1\\ansi\\ansicpg1252\\fromhtml1 {\\*\\htmltag19 <html>}{\\*\\htmltag50 <body>}{\\*\\htmltag64 <p>}Encapsulated {\\*\\htmltag84 <b>}RTF{\\*\\htmltag92 </b>} body{\\*\\htmltag72 </p>}{\\*\\htmltag58 </body>}{\\*\\htmltag27 </html>}}');
    const header = Buffer.alloc(16);
    header.writeUInt32LE(raw.length + 12, 0); header.writeUInt32LE(raw.length, 4); header.write('MELA', 8, 'latin1');
    const stream = Buffer.concat([header, raw]);
    add('/__substg1.0_10090102', stream);
    props.push(prop(0x1009, 0x0102, entry => entry.writeUInt32LE(stream.length, 8)));
  }
  add('/__properties_version1.0', Buffer.concat(props));
  const recipients = [['Alan Turing', 'alan@example.com', 1], ['Katherine Johnson', 'katherine@example.com', 2]];
  recipients.forEach(([name, email, type], index) => {
    const dir = `/__recip_version1.0_#${String(index).padStart(8, '0')}`;
    add(`${dir}/__substg1.0_3001001F`, utf16(name));
    add(`${dir}/__substg1.0_3003001F`, utf16(email));
    add(`${dir}/__substg1.0_39FE001F`, utf16(email));
    add(`${dir}/__properties_version1.0`, Buffer.concat([Buffer.alloc(8), prop(0x0C15, 0x0003, entry => entry.writeUInt32LE(type, 8))]));
  });
  const attachments = [['agenda.txt', 'text/plain', Buffer.from('1. Budget\n2. Compiler\n'), null], ['chart.png', 'image/png', pixel, 'chart@folio']];
  attachments.forEach(([name, mime, data, cid], index) => {
    const dir = `/__attach_version1.0_#${String(index).padStart(8, '0')}`;
    add(`${dir}/__substg1.0_3707001F`, utf16(name));
    add(`${dir}/__substg1.0_3704001F`, utf16(name));
    add(`${dir}/__substg1.0_3703001F`, utf16(name.slice(name.lastIndexOf('.'))));
    add(`${dir}/__substg1.0_370E001F`, utf16(mime));
    if (cid) add(`${dir}/__substg1.0_3712001F`, utf16(cid));
    add(`${dir}/__substg1.0_37010102`, data);
    add(`${dir}/__properties_version1.0`, Buffer.concat([Buffer.alloc(8), prop(0x3705, 0x0003, entry => entry.writeUInt32LE(1, 8)), prop(0x0E20, 0x0003, entry => entry.writeUInt32LE(data.length, 8))]));
  });
  return Buffer.from(CFB.write(cfb, { type: 'buffer' }));
}
