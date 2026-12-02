import { readFile, writeFile, rename, mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { simpleParser } from 'mailparser';
import MsgReaderModule from '@kenjiuno/msgreader';
import { decompressRTF } from '@kenjiuno/decompressrtf';
import { deEncapsulateSync } from 'rtf-stream-parser';
import iconv from 'iconv-lite';
import sanitizeHtml from 'sanitize-html';
import { convert as htmlToText } from 'html-to-text';
import { PDFDocument } from 'pdf-lib';
import sharp from 'sharp';

const MsgReader = MsgReaderModule.default ?? MsgReaderModule;
const unreadable = 'This email could not be read. Check that it is a valid, unencrypted EML or MSG file.';

const escape = value => String(value ?? '').replace(/[&<>"']/g, char => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[char]));
const cleanName = (name, fallback) => String(name || fallback).replace(/[\u0000-\u001f\\/]/g, '_').slice(0, 200) || fallback;
const bareCid = value => value ? String(value).trim().replace(/^<|>$/g, '').toLowerCase() : null;

function addressList(value) {
  const list = (Array.isArray(value) ? value : value ? [value] : []).flatMap(item => item.value || []);
  const format = ({ name, address, group }) => group ? `${name}: ${group.map(format).join(', ')};` : name && address && name !== address ? `${name} <${address}>` : address || name || '';
  return list.map(format).filter(Boolean);
}

function codepageDecode(bytes, codepage) {
  const encoding = codepage && codepage !== 65001 ? (codepage === 20127 ? 'ascii' : `cp${codepage}`) : 'utf8';
  return iconv.encodingExists(encoding) ? iconv.decode(Buffer.from(bytes), encoding) : Buffer.from(bytes).toString('utf8');
}

async function parseEml(buffer) {
  const mail = await simpleParser(buffer, { keepCidLinks: true, skipImageLinks: true, skipTextToHtml: true, skipTextLinks: true });
  return {
    subject: mail.subject || '',
    from: addressList(mail.from),
    to: addressList(mail.to),
    cc: addressList(mail.cc),
    bcc: addressList(mail.bcc),
    date: mail.date && !Number.isNaN(mail.date.getTime()) ? mail.date : null,
    html: typeof mail.html === 'string' ? mail.html : null,
    text: mail.text || null,
    attachments: (mail.attachments || []).map((item, index) => ({ name: cleanName(item.filename, `attachment-${index + 1}`), type: item.contentType || 'application/octet-stream', size: item.size ?? item.content?.length ?? 0, content: item.content || null, cid: bareCid(item.contentId || item.cid) })),
  };
}

function parseMsg(buffer) {
  const reader = new MsgReader(buffer.buffer.slice(buffer.byteOffset, buffer.byteOffset + buffer.byteLength));
  const data = reader.getFileData();
  if (!data || data.error || data.dataType !== 'msg') throw new Error(unreadable);
  const person = (name, email) => name && email && name !== email ? `${name} <${email}>` : email || name || '';
  const recipients = type => (data.recipients || []).filter(item => (item.recipType || 'to') === type).map(item => person(item.name, item.smtpAddress || (/@/.test(item.email || '') ? item.email : '') || item.email));
  let html = data.bodyHtml || (data.html?.length ? codepageDecode(data.html, data.internetCodepage) : null);
  let text = data.body || null;
  if (!html && data.compressedRtf?.length) {
    try {
      const rtf = Buffer.from(decompressRTF([...data.compressedRtf]));
      const result = deEncapsulateSync(rtf, { decode: (bytes, encoding) => iconv.decode(bytes, iconv.encodingExists(encoding) ? encoding : 'cp1252') });
      if (result.mode === 'html') html = String(result.text);
      else text ||= String(result.text);
    } catch { /* RTF without encapsulated HTML: keep the plain-text body. */ }
  }
  const dateValue = data.messageDeliveryTime || data.clientSubmitTime || data.creationTime;
  const date = dateValue ? new Date(dateValue) : null;
  const attachments = (data.attachments || []).map((item, index) => {
    let content = null;
    try { content = Buffer.from(reader.getAttachment(item).content); } catch { /* List the attachment even if its data stream is missing. */ }
    const fallback = `attachment-${index + 1}${item.innerMsgContent ? '.msg' : ''}`;
    const name = cleanName(item.innerMsgContent ? `${item.innerMsgContentFields?.subject || 'message'}.msg` : item.fileName || item.fileNameShort || item.name, fallback);
    return { name, type: item.attachMimeTag || (item.innerMsgContent ? 'application/vnd.ms-outlook' : 'application/octet-stream'), size: content?.length ?? item.contentLength ?? 0, content, cid: bareCid(item.pidContentId), hidden: !!item.attachmentHidden };
  });
  return {
    subject: data.subject || '',
    from: [person(data.senderName, data.senderSmtpAddress || data.sentRepresentingSmtpAddress || data.senderEmail)].filter(Boolean),
    to: recipients('to'), cc: recipients('cc'), bcc: recipients('bcc'),
    date: date && !Number.isNaN(date.getTime()) ? date : null,
    html, text, attachments,
  };
}

export async function parseEmail(input, from) {
  const buffer = await readFile(input);
  try { return from === 'msg' ? parseMsg(buffer) : await parseEml(buffer); }
  catch { throw new Error(unreadable); }
}

const safeValue = /^(?:[\w\s#.,%'"!\-/]+|(?:rgba?|hsla?)\([\d\s.,%/]+\))$/;
const styleNames = ['color', 'background-color', 'font', 'font-family', 'font-size', 'font-weight', 'font-style', 'text-align', 'text-decoration', 'text-transform', 'line-height', 'letter-spacing', 'vertical-align', 'white-space', 'width', 'height', 'max-width', 'min-width', 'margin', 'margin-top', 'margin-right', 'margin-bottom', 'margin-left', 'padding', 'padding-top', 'padding-right', 'padding-bottom', 'padding-left', 'border', 'border-top', 'border-right', 'border-bottom', 'border-left', 'border-color', 'border-style', 'border-width', 'border-collapse', 'border-radius'];
const rasterImage = /^data:image\/(?:png|jpe?g|gif|bmp|webp);base64,[a-z0-9+/=\s]+$/i;

// Email HTML is untrusted. Keep layout and inline images, but drop scripts,
// forms, stylesheets and every reference that could make an engine fetch a URL.
export function sanitizeEmailHtml(html, attachments) {
  const byCid = new Map(attachments.filter(item => item.cid && item.content && /^image\//i.test(item.type)).map(item => [item.cid, item]));
  const used = new Set();
  const clean = sanitizeHtml(html, {
    allowedTags: [...sanitizeHtml.defaults.allowedTags, 'img', 'font', 'center', 'u', 's', 'strike', 'col', 'colgroup'],
    allowedAttributes: { '*': ['style', 'align', 'valign', 'width', 'height', 'bgcolor', 'color', 'dir', 'colspan', 'rowspan', 'border', 'cellpadding', 'cellspacing', 'face', 'size'], a: ['href', 'name'], img: ['src', 'alt', 'width', 'height'] },
    allowedSchemes: ['http', 'https', 'mailto'],
    allowedSchemesByTag: { img: ['data'] },
    allowProtocolRelative: false,
    allowedStyles: { '*': Object.fromEntries([...styleNames.map(name => [name, [safeValue]]), ['display', [/^(?:none|block|inline|inline-block)$/]]]) },
    transformTags: {
      img: (tagName, attribs) => {
        const cid = /^cid:/i.test(attribs.src || '') ? bareCid(decodeURIComponent(attribs.src.slice(4))) : null;
        const image = cid && byCid.get(cid);
        if (image) { used.add(image); return { tagName, attribs: { ...fitImage(attribs, image.dimensions), src: `data:${image.type.toLowerCase()};base64,${image.content.toString('base64')}` } }; }
        return { tagName, attribs };
      },
    },
    exclusiveFilter: frame => frame.tag === 'img' && !rasterImage.test(frame.attribs.src || ''),
  });
  return { html: clean, inline: used };
}

// LibreOffice sizes unsized images from their DPI metadata, which can overflow
// the page. Give each inline image explicit pixel dimensions, capped to the text width.
const maxImageWidth = 600;
function fitImage(attribs, size) {
  const declared = Number.parseInt(attribs.width, 10);
  if (!size?.width || !size?.height) return attribs;
  const width = Math.min(declared > 0 ? declared : size.width, maxImageWidth);
  return { ...attribs, width: String(width), height: String(Math.max(1, Math.round(width * size.height / size.width))) };
}

async function measureImages(attachments) {
  for (const item of attachments) {
    if (!item.cid || !item.content || !/^image\//i.test(item.type)) continue;
    try { const { width, height } = await sharp(item.content, { limitInputPixels: 40_000_000 }).metadata(); item.dimensions = { width, height }; } catch { /* Unreadable images keep their own attributes. */ }
  }
}

const formatDate = date => date ? date.toUTCString().replace('GMT', 'UTC') : '';
const formatSize = bytes => bytes < 1024 ? `${bytes} B` : bytes < 1024 ** 2 ? `${(bytes / 1024).toFixed(1)} KB` : `${(bytes / 1024 ** 2).toFixed(1)} MB`;
const headerRows = email => [['From', email.from.join(', ')], ['To', email.to.join(', ')], ['Cc', email.cc.join(', ')], ['Bcc', email.bcc.join(', ')], ['Date', formatDate(email.date)]].filter(([, value]) => value);

export function emailDocument(email, { pdf = false } = {}) {
  const { html: body, inline } = email.html ? sanitizeEmailHtml(email.html, email.attachments) : { html: `<p>${escape(email.text || '').replace(/\r?\n/g, '<br>')}</p>`, inline: new Set() };
  const listed = email.attachments.filter(item => !inline.has(item) && !item.hidden);
  const title = email.subject || '(no subject)';
  return {
    listed,
    html: `<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>${escape(title)}</title>
<style>
body, h1, h2, h3, h4, h5, h6, p, td, li { font-family: 'Liberation Sans', 'DejaVu Sans', Arial, sans-serif; color: #16181d; }
body { font-size: 10.5pt; }
</style></head><body>
<h1 style="font-size: 16pt; margin: 0 0 8pt 0">${escape(title)}</h1>
<table cellpadding="2" cellspacing="0">${[...headerRows(email), ...(listed.length ? [['Attachments', String(listed.length)]] : [])].map(([label, value]) => `<tr><td align="left" valign="top" style="color: #5b616e; font-size: 9.5pt; padding-right: 14pt">${label}</td><td align="left" style="font-size: 9.5pt">${escape(value)}</td></tr>`).join('')}</table>
<hr>
<div class="body">${body}</div>
${listed.length ? `<hr><p style="font-size: 11pt; font-weight: bold; margin: 10pt 0 4pt 0">Attachments</p><ul style="margin-top: 0">${listed.map(item => `<li style="font-size: 9.5pt">${escape(item.name)} <span style="color: #5b616e">· ${escape(item.type)} · ${formatSize(item.size)}${pdf && item.content ? ' · embedded in this PDF' : ''}</span></li>`).join('')}</ul>` : ''}
</body></html>
`,
  };
}

export function emailText(email) {
  const lines = [`Subject: ${email.subject || '(no subject)'}`, ...headerRows(email).map(([label, value]) => `${label}: ${value}`), ''];
  const body = email.text || (email.html ? htmlToText(email.html, { wordwrap: false, selectors: [{ selector: 'img', format: 'skip' }] }) : '');
  lines.push(body.trim(), '');
  const listed = email.attachments.filter(item => !item.hidden && !(item.cid && email.html?.toLowerCase().includes(`cid:${item.cid}`)));
  if (listed.length) lines.push('Attachments:', ...listed.map(item => `- ${item.name} (${item.type}, ${formatSize(item.size)})`), '');
  return lines.join('\n');
}

export async function convertEmail({ input, output, work, from, to, signal, engines, office }) {
  const email = await parseEmail(input, from);
  signal?.throwIfAborted();
  if (to === 'txt') return writeFile(output, emailText(email));
  await measureImages(email.attachments);
  const { html, listed } = emailDocument(email, { pdf: to === 'pdf' });
  if (to === 'html') return writeFile(output, html);
  await mkdir(work, { recursive: true });
  const source = join(work, 'email.html');
  await writeFile(source, html);
  const pdf = await office({ input: source, work, filter: 'pdf:writer_pdf_Export', to: 'pdf', infilter: 'HTML (StarWriter)', signal, engines });
  const embedded = listed.filter(item => item.content);
  if (!embedded.length) return rename(pdf, output);
  // Embed the original attachments so the PDF keeps the whole message.
  const document = await PDFDocument.load(await readFile(pdf), { updateMetadata: false });
  const names = new Set();
  for (const item of embedded) {
    let name = item.name;
    for (let n = 2; names.has(name.toLowerCase()); n++) name = item.name.replace(/(\.[^.]*)?$/, ` (${n})$1`);
    names.add(name.toLowerCase());
    await document.attach(item.content, name, { mimeType: item.type, description: `Email attachment: ${item.name}` });
  }
  await writeFile(output, await document.save());
}
