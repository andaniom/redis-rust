import type { DecoderKind, EnvironmentKind, RedisKeyType } from '../types/api';

export interface SpectralTypeMeta {
  tag: string;
  label: string;
  color: string;
  wavelength: string;
}

export const KEY_TYPE_SPECTRAL: Record<RedisKeyType, SpectralTypeMeta> = {
  hash: { tag: 'HSH', label: 'Hash', color: '#FACC15', wavelength: '589nm' },
  string: { tag: 'STR', label: 'String', color: '#38BDF8', wavelength: '486nm' },
  stream: { tag: 'STM', label: 'Stream', color: '#A78BFA', wavelength: '405nm' },
  set: { tag: 'SET', label: 'Set', color: '#34D399', wavelength: '546nm' },
  timeseries: { tag: 'TS', label: 'TimeSeries', color: '#34D399', wavelength: '546nm' },
  zset: { tag: 'ZST', label: 'Sorted Set', color: '#FB923C', wavelength: '615nm' },
  list: { tag: 'LST', label: 'List', color: '#38BDF8', wavelength: '486nm' },
  rejson: { tag: 'JSN', label: 'ReJSON', color: '#F87171', wavelength: '656nm' },
  vector: { tag: 'VEC', label: 'Vector', color: '#818CF8', wavelength: '436nm' },
  array: { tag: 'ARR', label: 'Array', color: '#818CF8', wavelength: '436nm' },
  unknown: { tag: 'UNK', label: 'Unknown', color: '#8A8E96', wavelength: '—' },
};

export function getEnvColor(env: EnvironmentKind, readOnly: boolean): string {
  if (env === 'prod' && readOnly) return '#FACC15';
  if (env === 'prod') return '#F87171';
  if (env === 'staging') return '#FB923C';
  if (env === 'local') return '#34D399';
  return '#38BDF8';
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || Number.isNaN(bytes)) return '—';
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(kb >= 100 ? 0 : 1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(mb >= 100 ? 0 : 1)} MB`;
  const gb = mb / 1024;
  return `${gb.toFixed(2)} GB`;
}

export function formatTtl(ttlSecs: number | null | undefined): string {
  if (ttlSecs === null || ttlSecs === undefined) return '—';
  if (ttlSecs === -1) return '∞';
  if (ttlSecs === -2) return 'EXPIRED';
  if (ttlSecs < 60) return `${ttlSecs}s`;
  const mins = Math.floor(ttlSecs / 60);
  const secs = ttlSecs % 60;
  if (mins < 60) return `${String(mins).padStart(2, '0')}m ${String(secs).padStart(2, '0')}s`;
  const hrs = Math.floor(mins / 60);
  const remMins = mins % 60;
  if (hrs < 24) return `${String(hrs).padStart(2, '0')}h ${String(remMins).padStart(2, '0')}m`;
  const days = Math.floor(hrs / 24);
  const remHrs = hrs % 24;
  return `${days}d ${remHrs}h`;
}

export function formatDuration(secs: number): string {
  const days = Math.floor(secs / 86400);
  const hrs = Math.floor((secs % 86400) / 3600);
  const mins = Math.floor((secs % 3600) / 60);
  if (days > 0) return `${days}d ${hrs}h ${mins}m`;
  if (hrs > 0) return `${hrs}h ${mins}m`;
  return `${mins}m ${secs % 60}s`;
}

export function b64ToBytes(b64: string): Uint8Array {
  if (!b64) return new Uint8Array(0);
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    bytes[i] = bin.charCodeAt(i);
  }
  return bytes;
}

export function bytesToB64(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i++) {
    bin += String.fromCharCode(bytes[i]);
  }
  return btoa(bin);
}

export function utf8ToB64(text: string): string {
  return bytesToB64(new TextEncoder().encode(text));
}

export function b64ToUtf8(b64: string): string {
  try {
    return new TextDecoder('utf-8', { fatal: false }).decode(b64ToBytes(b64));
  } catch {
    return '';
  }
}

export function formatHexDump(bytes: Uint8Array, maxBytes = 65536): string {
  const slice = bytes.length > maxBytes ? bytes.subarray(0, maxBytes) : bytes;
  const lines: string[] = [];
  for (let offset = 0; offset < slice.length; offset += 16) {
    const chunk = slice.subarray(offset, offset + 16);
    const addr = offset.toString(16).padStart(8, '0');
    const hexParts: string[] = [];
    let ascii = '';
    for (let i = 0; i < 16; i++) {
      if (i < chunk.length) {
        const b = chunk[i];
        hexParts.push(b.toString(16).padStart(2, '0'));
        ascii += b >= 0x20 && b <= 0x7e ? String.fromCharCode(b) : '.';
      } else {
        hexParts.push('  ');
      }
      if (i === 7) hexParts.push('');
    }
    lines.push(`${addr}  ${hexParts.join(' ')}  |${ascii}|`);
  }
  if (bytes.length > maxBytes) {
    lines.push(`... truncated (${bytes.length - maxBytes} additional bytes not rendered)`);
  }
  return lines.join('\n');
}

export function formatBinaryDump(bytes: Uint8Array, maxBytes = 4096): string {
  const slice = bytes.length > maxBytes ? bytes.subarray(0, maxBytes) : bytes;
  const lines: string[] = [];
  for (let i = 0; i < slice.length; i += 4) {
    const chunk = slice.subarray(i, i + 4);
    const addr = i.toString(16).padStart(6, '0');
    const bits = Array.from(chunk)
      .map((b) => b.toString(2).padStart(8, '0'))
      .join(' ');
    lines.push(`${addr}  ${bits}`);
  }
  if (bytes.length > maxBytes) {
    lines.push(`... truncated (${bytes.length - maxBytes} additional bytes)`);
  }
  return lines.join('\n');
}

export function tryPrettyJson(text: string): { valid: boolean; formatted: string } {
  const trimmed = text.trim();
  if (!trimmed.startsWith('{') && !trimmed.startsWith('[')) {
    return { valid: false, formatted: text };
  }
  try {
    const parsed = JSON.parse(trimmed);
    return { valid: true, formatted: JSON.stringify(parsed, null, 2) };
  } catch {
    return { valid: false, formatted: text };
  }
}

export const DECODER_OPTIONS: { kind: DecoderKind; label: string; group: 'auto' | 'text' | 'compression' | 'binary' }[] = [
  { kind: 'auto', label: 'Auto Detect', group: 'auto' },
  { kind: 'text', label: 'UTF-8 Text', group: 'text' },
  { kind: 'json', label: 'JSON Format', group: 'text' },
  { kind: 'hex', label: 'Hex Dump', group: 'text' },
  { kind: 'binary', label: 'Binary Bits', group: 'text' },
  { kind: 'gzip', label: 'Gzip', group: 'compression' },
  { kind: 'deflate', label: 'Deflate (zlib)', group: 'compression' },
  { kind: 'deflate_raw', label: 'Deflate Raw', group: 'compression' },
  { kind: 'brotli', label: 'Brotli', group: 'compression' },
  { kind: 'msgpack', label: 'MessagePack', group: 'binary' },
  { kind: 'protobuf', label: 'Protobuf', group: 'binary' },
  { kind: 'php_serialize', label: 'PHP Serialize', group: 'binary' },
  { kind: 'java_serialize', label: 'Java Serialize', group: 'binary' },
  { kind: 'pickle', label: 'Python Pickle', group: 'binary' },
  { kind: 'custom', label: 'Custom Formatter', group: 'binary' },
];
