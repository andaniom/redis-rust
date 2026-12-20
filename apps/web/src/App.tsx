import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  ChevronDown,
  ChevronRight,
  Clock,
  Copy,
  Database,
  Download,
  Folder,
  FolderOpen,
  HardDrive,
  Lock,
  Play,
  Plus,
  RefreshCw,
  Search,
  Server,
  Settings,
  Square,
  Terminal,
  Trash2,
  Unlock,
  Upload,
  X,
  Zap,
} from 'lucide-react';
import { api, isTauriRuntime } from './lib/transport';
import { getDict } from './lib/i18n';
import {
  formatBytes,
  formatDuration,
  formatTtl,
  getEnvColor,
  KEY_TYPE_SPECTRAL,
} from './lib/spectral';
import type {
  AppSettings,
  CommandCatalogItem,
  CommandLogEntry,
  ConnectionConfig,
  ConnectionGroup,
  ConnectionStatus,
  CustomFormatter,
  DecodeResponse,
  DecoderKind,
  EnvironmentKind,
  HotKeyStat,
  KeyDetail,
  KeySummary,
  MemoryAnalysisResponse,
  ProtobufProfile,
  RedisKeyType,
  ServerStatusResponse,
  SlowLogEntry,
  StreamEvent,
} from './types/api';

type MainTabKind = 'key' | 'status' | 'slowlog' | 'memory' | 'hotkeys' | 'cli';
type DiagTabKind = 'cli' | 'log' | 'monitor' | 'pubsub' | 'slowlog' | 'memory' | 'hotkeys';

interface WorkspaceTab {
  id: string;
  kind: MainTabKind;
  title: string;
  connId: string;
  db: number;
  keyB64?: string;
  keyType?: RedisKeyType;
}

interface TreeNode {
  name: string;
  fullPath: string;
  isFolder: boolean;
  count: number;
  children: Map<string, TreeNode>;
  summary?: KeySummary;
}

const DECODER_OPTIONS: { value: DecoderKind; label: string }[] = [
  { value: 'auto', label: 'Auto' },
  { value: 'text', label: 'Text' },
  { value: 'json', label: 'JSON' },
  { value: 'hex', label: 'Hex' },
  { value: 'binary', label: 'Binary' },
  { value: 'gzip', label: 'Gzip' },
  { value: 'deflate', label: 'Deflate' },
  { value: 'deflate_raw', label: 'DeflateRaw' },
  { value: 'brotli', label: 'Brotli' },
  { value: 'msgpack', label: 'Msgpack' },
  { value: 'protobuf', label: 'Protobuf' },
  { value: 'php_serialize', label: 'PHP Serialize' },
  { value: 'java_serialize', label: 'Java Serialize' },
  { value: 'pickle', label: 'Pickle' },
  { value: 'custom', label: 'Custom' },
];

const KEY_TYPE_OPTIONS: RedisKeyType[] = [
  'string',
  'hash',
  'list',
  'set',
  'zset',
  'stream',
  'rejson',
];

function buildKeyTree(keys: KeySummary[], separator: string): TreeNode {
  const root: TreeNode = {
    name: '',
    fullPath: '',
    isFolder: true,
    count: keys.length,
    children: new Map(),
  };
  const sep = separator || ':';
  for (const item of keys) {
    const parts = item.key.split(sep);
    let curr = root;
    for (let i = 0; i < parts.length; i++) {
      const part = parts[i];
      const isLast = i === parts.length - 1;
      const prefix = parts.slice(0, i + 1).join(sep);
      if (isLast) {
        curr.children.set(`__key__:${item.key}`, {
          name: part,
          fullPath: item.key,
          isFolder: false,
          count: 1,
          children: new Map(),
          summary: item,
        });
      } else {
        const folderKey = `__dir__:${prefix}`;
        let next = curr.children.get(folderKey);
        if (!next) {
          next = {
            name: part,
            fullPath: prefix + sep,
            isFolder: true,
            count: 0,
            children: new Map(),
          };
          curr.children.set(folderKey, next);
        }
        next.count += 1;
        curr = next;
      }
    }
  }
  return root;
}

function emptyConnection(): ConnectionConfig {
  return {
    id: '',
    name: '',
    group_id: null,
    host: '127.0.0.1',
    port: 6379,
    username: null,
    password: null,
    db: 0,
    mode: 'standalone',
    sentinel: null,
    ssh: {
      enabled: false,
      host: '',
      port: 22,
      username: '',
      password: null,
      private_key_path: null,
      passphrase: null,
      use_ssh_agent: false,
      timeout_secs: 15,
    },
    tls: {
      enabled: false,
      ca_cert_path: null,
      client_cert_path: null,
      client_key_path: null,
      reject_unauthorized: true,
    },
    read_only: false,
    environment: 'local',
    color_mark: null,
    separator: ':',
    db_aliases: {},
    nat_map: {},
  };
}

function jsonHighlight(text: string): React.ReactNode {
  const lines = text.split('\n');
  return lines.map((line, i) => {
    const m = line.match(/^(\s*)"([^"]+)"(\s*:\s*)(.*)$/);
    if (m) {
      const [, indent, key, colon, rest] = m;
      const isStr = rest.trimStart().startsWith('"');
      const isNumOrBool = /^(true|false|null|-?\d)/.test(rest.trimStart());
      return (
        <div key={i}>
          {indent}
          <span style={{ color: '#38BDF8' }}>"{key}"</span>
          <span style={{ color: '#8A8E96' }}>{colon}</span>
          <span
            style={{
              color: isStr ? '#EAE6DF' : isNumOrBool ? '#FACC15' : '#9CA3AF',
            }}
          >
            {rest}
          </span>
        </div>
      );
    }
    return <div key={i}>{line || ' '}</div>;
  });
}

function envBadgeClass(env: EnvironmentKind, readOnly: boolean): string {
  if (env === 'prod' && readOnly) return 'er-env-badge er-env-badge--prod-ro';
  if (env === 'prod') return 'er-env-badge er-env-badge--prod-rw';
  if (env === 'staging') return 'er-env-badge er-env-badge--staging';
  if (env === 'local') return 'er-env-badge er-env-badge--local';
  return 'er-env-badge er-env-badge--custom';
}

function tickClass(status: ConnectionStatus | undefined, active: boolean, conn: ConnectionConfig): string {
  if (active && conn.environment === 'prod' && conn.read_only) {
    return 'er-conn-tick er-conn-tick--prod-ro-active';
  }
  switch (status?.state) {
    case 'connected':
      return 'er-conn-tick er-conn-tick--connected';
    case 'scanning':
    case 'connecting':
      return 'er-conn-tick er-conn-tick--scanning';
    case 'error':
      return 'er-conn-tick er-conn-tick--error';
    default:
      return 'er-conn-tick er-conn-tick--disconnected';
  }
}

export function App() {
  const [settings, setSettings] = useState<AppSettings>({
    font_family: 'IBM Plex Sans',
    scan_count: 500,
    key_separator: ':',
    over_size_mb: 20,
    language: 'en',
    cli_max_history: 200,
  });
  const dict = useMemo(() => getDict((settings.language as 'en' | 'id' | 'zh') || 'en'), [settings.language]);

  const [connections, setConnections] = useState<ConnectionConfig[]>([]);
  const [groups, setGroups] = useState<ConnectionGroup[]>([]);
  const [statuses, setStatuses] = useState<Record<string, ConnectionStatus>>({});
  const [activeConnId, setActiveConnId] = useState<string | null>(null);
  const [activeDb, setActiveDb] = useState<number>(0);
  const [connFilter, setConnFilter] = useState('');

  // Key Explorer
  const [scanPattern, setScanPattern] = useState('*');
  const [scanHistory, setScanHistory] = useState<string[]>(['*', 'session:*', 'cache:*', 'queue:*']);
  const [keys, setKeys] = useState<KeySummary[]>([]);
  const [scanCursor, setScanCursor] = useState('0');
  const [scanFinished, setScanFinished] = useState(true);
  const [totalDbKeys, setTotalDbKeys] = useState(0);
  const [isScanning, setIsScanning] = useState(false);
  const [viewMode, setViewMode] = useState<'tree' | 'flat'>('tree');
  const [expandedFolders, setExpandedFolders] = useState<Set<string>>(new Set());
  const [selectedKeyB64, setSelectedKeyB64] = useState<string | null>(null);
  const [multiSelectMode, setMultiSelectMode] = useState(false);
  const [checkedKeys, setCheckedKeys] = useState<Set<string>>(new Set());

  // Tabs & Active Inspector
  const [tabs, setTabs] = useState<WorkspaceTab[]>([]);
  const [activeTabId, setActiveTabId] = useState<string | null>(null);
  const [keyDetail, setKeyDetail] = useState<KeyDetail | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(false);
  const [decoderKind, setDecoderKind] = useState<DecoderKind>('auto');
  const [decodeRes, setDecodeRes] = useState<DecodeResponse | null>(null);
  const [editValue, setEditValue] = useState('');
  const [streamSubTab, setStreamSubTab] = useState<'entries' | 'groups'>('entries');
  const [fieldFilter, setFieldFilter] = useState('');
  const [ttlDraft, setTtlDraft] = useState('');
  const [, setRenameDraft] = useState('');
  const [notice, setNotice] = useState<{ kind: 'ok' | 'warn' | 'danger'; text: string } | null>(null);

  // Diagnostics drawer
  const [diagOpen, setDiagOpen] = useState(true);
  const [diagTab, setDiagTab] = useState<DiagTabKind>('cli');
  const [cliInput, setCliInput] = useState('');
  const [cliLines, setCliLines] = useState<{ cmd: string; out: string; ms: number; err?: boolean; ro?: boolean }[]>([]);
  const [cliHistory, setCliHistory] = useState<string[]>([]);
  const [cliHistIdx, setCliHistIdx] = useState(-1);
  const [catalog, setCatalog] = useState<CommandCatalogItem[]>([]);
  const [commandLogs, setCommandLogs] = useState<CommandLogEntry[]>([]);
  const [monitorRunning, setMonitorRunning] = useState(false);
  const [monitorLines, setMonitorLines] = useState<{ ts: string; line: string }[]>([]);
  const [pubsubChannels, setPubsubChannels] = useState('events:*');
  const [pubsubSubscribed, setPubsubSubscribed] = useState(false);
  const [pubsubMessages, setPubsubMessages] = useState<{ ch: string; payload: string }[]>([]);
  const [pubsubPubChannel, setPubsubPubChannel] = useState('events:test');
  const [pubsubPubMsg, setPubsubPubMsg] = useState('');
  const [serverStatus, setServerStatus] = useState<ServerStatusResponse | null>(null);
  const [slowLog, setSlowLog] = useState<SlowLogEntry[]>([]);
  const [memoryData, setMemoryData] = useState<MemoryAnalysisResponse | null>(null);
  const [hotKeys, setHotKeys] = useState<HotKeyStat[]>([]);

  // Modals
  const [connModalOpen, setConnModalOpen] = useState(false);
  const [editingConn, setEditingConn] = useState<ConnectionConfig>(emptyConnection());
  const [testResult, setTestResult] = useState<{ ok: boolean; msg: string } | null>(null);
  const [newKeyModalOpen, setNewKeyModalOpen] = useState(false);
  const [newKeyName, setNewKeyName] = useState('');
  const [newKeyType, setNewKeyType] = useState<RedisKeyType>('string');
  const [newKeyTtl, setNewKeyTtl] = useState('');
  const [newKeyValue, setNewKeyValue] = useState('');
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [formatters, setFormatters] = useState<CustomFormatter[]>([]);
  const [profiles, setProfiles] = useState<ProtobufProfile[]>([]);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [paletteQuery, setPaletteQuery] = useState('');

  const cliInputRef = useRef<HTMLInputElement>(null);

  const activeConn = useMemo(
    () => connections.find((c) => c.id === activeConnId) ?? null,
    [connections, activeConnId]
  );
  const activeStatus = activeConnId ? statuses[activeConnId] : undefined;
  const activeTab = useMemo(() => tabs.find((t) => t.id === activeTabId) ?? null, [tabs, activeTabId]);

  const showNotice = useCallback((kind: 'ok' | 'warn' | 'danger', text: string) => {
    setNotice({ kind, text });
    window.setTimeout(() => setNotice((prev) => (prev?.text === text ? null : prev)), 4500);
  }, []);

  // Initial load
  useEffect(() => {
    let mounted = true;
    (async () => {
      const [conns, grps, sts, setts, cat, fmts, profs, logs] = await Promise.all([
        api.listConnections(),
        api.listGroups(),
        api.listStatuses(),
        api.getSettings(),
        api.getCommandCatalog(),
        api.listCustomFormatters(),
        api.listProtobufProfiles(),
        api.getCommandLog(),
      ]);
      if (!mounted) return;
      setConnections(conns);
      setGroups(grps);
      setStatuses(sts);
      setSettings(setts);
      setCatalog(cat);
      setFormatters(fmts);
      setProfiles(profs);
      setCommandLogs(logs);
      if (conns.length > 0) {
        setActiveConnId(conns[0].id);
        setActiveDb(conns[0].db);
      }
    })().catch((e) => showNotice('danger', String(e)));

    const unsub = api.subscribeEvents((ev: StreamEvent) => {
      if (ev.event === 'command_log') {
        setCommandLogs((prev) => [ev.entry, ...prev].slice(0, 300));
      } else if (ev.event === 'monitor_line') {
        setMonitorLines((prev) => [{ ts: ev.timestamp, line: ev.line }, ...prev].slice(0, 300));
      } else if (ev.event === 'pub_sub_message') {
        setPubsubMessages((prev) => [{ ch: ev.channel, payload: ev.payload }, ...prev].slice(0, 200));
      }
    });
    return () => {
      mounted = false;
      unsub();
    };
  }, [showNotice]);

  // Scan keys helper
  const runScan = useCallback(
    async (connId: string, db: number, pattern: string, cursor = '0', loadAll = false, append = false) => {
      setIsScanning(true);
      try {
        const res = await api.scanKeys(connId, {
          db,
          pattern: pattern.trim() || '*',
          cursor,
          count: settings.scan_count || 500,
          load_all: loadAll,
        });
        setKeys((prev) => {
          if (!append) return res.keys;
          const seen = new Set(prev.map((k) => k.key_b64));
          return [...prev, ...res.keys.filter((k) => !seen.has(k.key_b64))];
        });
        setScanCursor(res.next_cursor);
        setScanFinished(res.finished);
        setTotalDbKeys(res.total_db_keys);
        if (pattern.trim() && !scanHistory.includes(pattern.trim())) {
          setScanHistory((prev) => [pattern.trim(), ...prev].slice(0, 10));
        }
        // Auto-expand first level folders
        if (!append && res.keys.length > 0) {
          const sep = activeConn?.separator || ':';
          const initial = new Set<string>();
          for (const k of res.keys.slice(0, 30)) {
            const first = k.key.split(sep)[0];
            if (k.key.includes(sep)) initial.add(first + sep);
          }
          setExpandedFolders(initial);
        }
      } catch (e) {
        showNotice('danger', `SCAN failed: ${String(e)}`);
      } finally {
        setIsScanning(false);
      }
    },
    [activeConn?.separator, scanHistory, settings.scan_count, showNotice]
  );

  // When active connection changes and is connected, scan its keys
  useEffect(() => {
    if (!activeConnId) return;
    const st = statuses[activeConnId];
    if (st?.state === 'connected') {
      void runScan(activeConnId, activeDb, scanPattern, '0', false, false);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeConnId, activeDb, statuses[activeConnId ?? '']?.state]);

  const loadKeyDetail = useCallback(
    async (connId: string, db: number, keyB64: string) => {
      setLoadingDetail(true);
      try {
        const detail = await api.getKeyDetail(connId, db, keyB64);
        setKeyDetail(detail);
        setSelectedKeyB64(keyB64);
        setTtlDraft(detail.ttl_secs >= 0 ? String(detail.ttl_secs) : '');
        setRenameDraft(detail.key);

        if (detail.value.kind === 'string') {
          const dec = await api.decodePayload({
            raw_b64: detail.value.raw_b64,
            decoder: decoderKind,
          });
          setDecodeRes(dec);
          setEditValue(dec.output_text);
        } else if (detail.value.kind === 'rejson') {
          setDecodeRes(null);
          setEditValue(detail.value.json_text);
        } else {
          setDecodeRes(null);
          setEditValue('');
        }

        const tabId = `key:${connId}:${db}:${keyB64}`;
        setTabs((prev) =>
          prev.some((t) => t.id === tabId)
            ? prev
            : [...prev, { id: tabId, kind: 'key', title: detail.key, connId, db, keyB64, keyType: detail.key_type }]
        );
        setActiveTabId(tabId);
      } catch (e) {
        showNotice('danger', `Load key failed: ${String(e)}`);
      } finally {
        setLoadingDetail(false);
      }
    },
    [decoderKind, showNotice]
  );

  // Re-decode when decoder changes
  useEffect(() => {
    if (!keyDetail || keyDetail.value.kind !== 'string') return;
    const rawB64 = keyDetail.value.raw_b64;
    void api.decodePayload({ raw_b64: rawB64, decoder: decoderKind }).then((res) => {
      setDecodeRes(res);
      setEditValue(res.output_text);
    });
  }, [decoderKind, keyDetail]);

  // Global keyboard shortcuts: Cmd/Ctrl+K palette, Cmd/Ctrl+R refresh
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'r') {
        e.preventDefault();
        if (activeConnId) {
          void runScan(activeConnId, activeDb, scanPattern, '0', false, false);
          if (selectedKeyB64) void loadKeyDetail(activeConnId, activeDb, selectedKeyB64);
        }
      } else if (e.key === 'Escape') {
        setPaletteOpen(false);
        setConnModalOpen(false);
        setNewKeyModalOpen(false);
        setSettingsOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [activeConnId, activeDb, loadKeyDetail, runScan, scanPattern, selectedKeyB64]);

  const handleConnectToggle = async (conn: ConnectionConfig) => {
    const st = statuses[conn.id];
    if (st?.state === 'connected') {
      const next = await api.disconnect(conn.id);
      setStatuses((prev) => ({ ...prev, [conn.id]: next }));
      return;
    }
    try {
      const next = await api.connect(conn.id);
      setStatuses((prev) => ({ ...prev, [conn.id]: next }));
      setActiveConnId(conn.id);
      setActiveDb(conn.db);
      showNotice('ok', `Connected to ${conn.name}`);
    } catch (e) {
      showNotice('danger', `Connect failed: ${String(e)}`);
    }
  };

  const handleSaveConnection = async () => {
    if (!editingConn.name.trim()) {
      showNotice('warn', 'Connection name is required');
      return;
    }
    try {
      const saved = await api.saveConnection(editingConn);
      setConnections((prev) => {
        const idx = prev.findIndex((c) => c.id === saved.id);
        return idx >= 0 ? prev.map((c) => (c.id === saved.id ? saved : c)) : [...prev, saved];
      });
      setConnModalOpen(false);
      showNotice('ok', `Saved connection ${saved.name}`);
    } catch (e) {
      showNotice('danger', String(e));
    }
  };

  const handleTestConnection = async () => {
    setTestResult(null);
    const res = await api.testConnection(editingConn);
    setTestResult({
      ok: res.ok,
      msg: res.ok
        ? `${res.message}${res.latency_ms ? ` (${res.latency_ms.toFixed(1)} ms)` : ''}${res.redis_version ? ` · Redis ${res.redis_version}` : ''}`
        : res.message,
    });
  };

  const handleSaveValue = async () => {
    if (!activeConn || !keyDetail) return;
    if (activeConn.read_only) {
      showNotice('warn', dict.readOnlyLocked);
      return;
    }
    try {
      if (keyDetail.value.kind === 'string') {
        await api.updateKey(activeConn.id, {
          db: activeDb,
          key_b64: keyDetail.key_b64,
          action: 'set_string',
          payload: { value: editValue },
        });
      } else if (keyDetail.value.kind === 'rejson') {
        await api.updateKey(activeConn.id, {
          db: activeDb,
          key_b64: keyDetail.key_b64,
          action: 'set_json',
          payload: { value: editValue },
        });
      }
      showNotice('ok', `Saved ${keyDetail.key}`);
      await loadKeyDetail(activeConn.id, activeDb, keyDetail.key_b64);
    } catch (e) {
      showNotice('danger', String(e));
    }
  };

  const handleSetTtl = async () => {
    if (!activeConn || !keyDetail) return;
    if (activeConn.read_only) {
      showNotice('warn', dict.readOnlyLocked);
      return;
    }
    const secs = ttlDraft.trim() === '' ? -1 : parseInt(ttlDraft, 10);
    if (Number.isNaN(secs)) return;
    try {
      await api.setKeyTtl(activeConn.id, activeDb, keyDetail.key_b64, secs);
      showNotice('ok', secs > 0 ? `TTL set to ${secs}s` : 'Key persisted (no expiry)');
      await loadKeyDetail(activeConn.id, activeDb, keyDetail.key_b64);
    } catch (e) {
      showNotice('danger', String(e));
    }
  };

  const handleDeleteCurrentKey = async () => {
    if (!activeConn || !keyDetail) return;
    if (activeConn.read_only) {
      showNotice('warn', dict.readOnlyLocked);
      return;
    }
    if (!window.confirm(`Delete key "${keyDetail.key}"?`)) return;
    try {
      await api.deleteKey(activeConn.id, activeDb, keyDetail.key_b64);
      setKeys((prev) => prev.filter((k) => k.key_b64 !== keyDetail.key_b64));
      setKeyDetail(null);
      setSelectedKeyB64(null);
      showNotice('ok', `Deleted ${keyDetail.key}`);
    } catch (e) {
      showNotice('danger', String(e));
    }
  };

  const handleBatchDelete = async () => {
    if (!activeConn || checkedKeys.size === 0) return;
    if (activeConn.read_only) {
      showNotice('warn', dict.readOnlyLocked);
      return;
    }
    if (!window.confirm(`Delete ${checkedKeys.size} selected keys?`)) return;
    try {
      const res = await api.batchDeleteKeys(activeConn.id, {
        db: activeDb,
        keys_b64: Array.from(checkedKeys),
      });
      setKeys((prev) => prev.filter((k) => !checkedKeys.has(k.key_b64)));
      setCheckedKeys(new Set());
      setMultiSelectMode(false);
      showNotice('ok', `Deleted ${res.deleted_count} keys`);
    } catch (e) {
      showNotice('danger', String(e));
    }
  };

  const handleCreateKey = async () => {
    if (!activeConn || !newKeyName.trim()) return;
    try {
      const ttl = newKeyTtl.trim() ? parseInt(newKeyTtl, 10) : null;
      let val: unknown = newKeyValue;
      if (newKeyType === 'hash') val = { field: 'field1', value: newKeyValue || 'value1' };
      if (newKeyType === 'zset') val = { member: newKeyValue || 'member1', score: 1 };
      if (newKeyType === 'stream') val = { field: 'event', value: newKeyValue || 'init' };
      await api.createKey(activeConn.id, {
        db: activeDb,
        key: newKeyName.trim(),
        key_type: newKeyType,
        ttl_secs: ttl && !Number.isNaN(ttl) ? ttl : null,
        value: val,
      });
      setNewKeyModalOpen(false);
      setNewKeyName('');
      setNewKeyValue('');
      setNewKeyTtl('');
      showNotice('ok', `Created ${newKeyName.trim()}`);
      await runScan(activeConn.id, activeDb, scanPattern, '0', false, false);
    } catch (e) {
      showNotice('danger', String(e));
    }
  };

  const handleExecuteCli = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeConnId || !cliInput.trim()) return;
    const cmd = cliInput.trim();
    setCliInput('');
    setCliHistory((prev) => [cmd, ...prev].slice(0, settings.cli_max_history || 200));
    setCliHistIdx(-1);
    try {
      const res = await api.executeCli(activeConnId, activeDb, cmd);
      setCliLines((prev) => [
        ...prev,
        {
          cmd,
          out: res.output,
          ms: res.duration_ms,
          err: res.is_error,
          ro: res.blocked_read_only,
        },
      ]);
      if (res.new_db !== null && res.new_db !== undefined) {
        setActiveDb(res.new_db);
      }
    } catch (err) {
      setCliLines((prev) => [...prev, { cmd, out: String(err), ms: 0, err: true }]);
    }
  };

  const loadDiagnosticsData = useCallback(
    async (kind: MainTabKind | DiagTabKind) => {
      if (!activeConnId) return;
      try {
        if (kind === 'status') {
          setServerStatus(await api.getServerStatus(activeConnId));
        } else if (kind === 'slowlog') {
          setSlowLog(await api.getSlowLog(activeConnId, 64));
        } else if (kind === 'memory') {
          setMemoryData(await api.analyzeMemory(activeConnId, activeDb, scanPattern, 500));
        } else if (kind === 'hotkeys') {
          setHotKeys(await api.getHotKeys(activeConnId, activeDb, 200));
        } else if (kind === 'log') {
          setCommandLogs(await api.getCommandLog());
        }
      } catch (e) {
        showNotice('danger', String(e));
      }
    },
    [activeConnId, activeDb, scanPattern, showNotice]
  );

  const openWorkspaceTab = (kind: MainTabKind, title: string) => {
    if (!activeConnId) return;
    const id = `${kind}:${activeConnId}`;
    setTabs((prev) => (prev.some((t) => t.id === id) ? prev : [...prev, { id, kind, title, connId: activeConnId, db: activeDb }]));
    setActiveTabId(id);
    void loadDiagnosticsData(kind);
  };

  const filteredConnections = useMemo(() => {
    const q = connFilter.trim().toLowerCase();
    if (!q) return connections;
    return connections.filter(
      (c) => c.name.toLowerCase().includes(q) || c.host.toLowerCase().includes(q)
    );
  }, [connections, connFilter]);

  const groupedConnections = useMemo(() => {
    const map = new Map<string, { label: string; items: ConnectionConfig[] }>();
    for (const g of groups) {
      map.set(g.id, { label: g.name, items: [] });
    }
    const ungrouped: ConnectionConfig[] = [];
    for (const c of filteredConnections) {
      if (c.group_id && map.has(c.group_id)) {
        map.get(c.group_id)!.items.push(c);
      } else {
        ungrouped.push(c);
      }
    }
    const list = Array.from(map.values()).filter((g) => g.items.length > 0);
    if (ungrouped.length > 0) list.push({ label: 'Other', items: ungrouped });
    return list;
  }, [filteredConnections, groups]);

  const cliSuggestion = useMemo(() => {
    const token = cliInput.trim().split(/\s+/)[0]?.toUpperCase();
    if (!token) return null;
    return catalog.find((c) => c.name.toUpperCase() === token || c.name.toUpperCase().startsWith(token)) ?? null;
  }, [catalog, cliInput]);

  const treeRoot = useMemo(
    () => buildKeyTree(keys, activeConn?.separator || settings.key_separator || ':'),
    [activeConn?.separator, keys, settings.key_separator]
  );

  const renderTree = (node: TreeNode, depth = 0): React.ReactNode => {
    const entries = Array.from(node.children.values()).sort((a, b) => {
      if (a.isFolder !== b.isFolder) return a.isFolder ? -1 : 1;
      return a.name.localeCompare(b.name);
    });
    return entries.map((child) => {
      if (child.isFolder) {
        const open = expandedFolders.has(child.fullPath);
        return (
          <React.Fragment key={child.fullPath}>
            <div
              className="er-key-row"
              style={{ paddingLeft: 10 + depth * 14 }}
              onClick={() =>
                setExpandedFolders((prev) => {
                  const next = new Set(prev);
                  if (next.has(child.fullPath)) next.delete(child.fullPath);
                  else next.add(child.fullPath);
                  return next;
                })
              }
            >
              <span style={{ display: 'flex', alignItems: 'center', gap: 6, color: '#9CA3AF', minWidth: 0, flex: 1 }}>
                {open ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
                {open ? <FolderOpen size={13} /> : <Folder size={13} />}
                <span className="er-key-name">{child.name}</span>
              </span>
              <span className="er-key-ttl">{child.count}</span>
            </div>
            {open && renderTree(child, depth + 1)}
          </React.Fragment>
        );
      }
      const item = child.summary!;
      const meta = KEY_TYPE_SPECTRAL[item.key_type] ?? KEY_TYPE_SPECTRAL.unknown;
      const isSelected = selectedKeyB64 === item.key_b64;
      const isChecked = checkedKeys.has(item.key_b64);
      return (
        <div
          key={item.key_b64}
          className={`er-key-row ${isSelected ? 'er-key-row--active' : ''} ${multiSelectMode ? 'er-key-row--multiselect' : ''}`}
          style={{
            paddingLeft: 10 + depth * 14,
            borderLeft: `2px solid ${meta.color}`,
          }}
          onClick={() => {
            if (multiSelectMode) {
              setCheckedKeys((prev) => {
                const next = new Set(prev);
                if (next.has(item.key_b64)) next.delete(item.key_b64);
                else next.add(item.key_b64);
                return next;
              });
            } else if (activeConnId) {
              void loadKeyDetail(activeConnId, activeDb, item.key_b64);
            }
          }}
        >
          {multiSelectMode && (
            <input
              type="checkbox"
              checked={isChecked}
              onChange={() => {}}
              style={{ marginRight: 6, accentColor: '#FACC15' }}
            />
          )}
          <span
            style={{
              fontFamily: 'var(--font-mono)',
              fontSize: 10,
              fontWeight: 600,
              color: meta.color,
              width: 34,
              flexShrink: 0,
            }}
          >
            {meta.tag}
          </span>
          <span className="er-key-name" title={item.key}>
            {child.name}
          </span>
          <span className="er-key-ttl">{formatTtl(item.ttl_secs)}</span>
        </div>
      );
    });
  };

  return (
    <div style={{ display: 'grid', gridTemplateRows: '40px 34px 1fr 24px', width: '100%', height: '100%', overflow: 'hidden', background: 'var(--bg-void)' }}>
      {/* 1. Persistent 40px Environment Safety Header */}
      <header
        style={{
          background: 'var(--bg-header)',
          borderBottom: '1px solid var(--border-graphite)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          padding: '0 14px',
          gap: 12,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0 }}>
          <div className="er-brand" style={{ display: 'flex', alignItems: 'center', gap: 7, fontFamily: 'var(--font-rank)', fontWeight: 700, fontSize: 13.5, letterSpacing: '-0.01em' }}>
            <span style={{ width: 6, height: 14, background: '#FACC15', display: 'inline-block' }} />
            <span>redis-rust</span>
          </div>

          {activeConn && (
            <>
              <span className={envBadgeClass(activeConn.environment, activeConn.read_only)}>
                {activeConn.read_only ? <Lock size={11} /> : <Unlock size={11} />}
                <span>
                  {activeConn.environment.toUpperCase()}
                  {activeConn.read_only ? ' · READ-ONLY' : ''}
                </span>
              </span>

              <div className="er-breadcrumb" style={{ display: 'flex', alignItems: 'center', gap: 6, fontFamily: 'var(--font-mono)', fontSize: 12, minWidth: 0 }}>
                <span style={{ color: 'var(--ink-primary)', fontWeight: 600 }}>{activeConn.name}</span>
                <span className="er-breadcrumb-sep" style={{ color: 'var(--ink-dim)' }}>/</span>
                <select
                  className="er-breadcrumb-db-select"
                  value={activeDb}
                  onChange={(e) => setActiveDb(Number(e.target.value))}
                  style={{ padding: '1px 6px', fontSize: 11.5, fontFamily: 'var(--font-mono)' }}
                >
                  {Array.from({ length: 16 }, (_, db) => (
                    <option key={db} value={db}>
                      DB {db}
                      {activeConn.db_aliases[db] ? ` (${activeConn.db_aliases[db]})` : ''}
                    </option>
                  ))}
                </select>
                {keyDetail && (
                  <>
                    <span className="er-breadcrumb-sep" style={{ color: 'var(--ink-dim)' }}>/</span>
                    <span className="er-breadcrumb-key" style={{ color: '#FACC15', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: 280 }}>
                      {keyDetail.key}
                    </span>
                  </>
                )}
              </div>
            </>
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 14, fontFamily: 'var(--font-mono)', fontSize: 11.5, fontVariantNumeric: 'tabular-nums', color: 'var(--ink-secondary)' }}>
          {activeStatus?.ssh_local_port && (
            <span style={{ color: '#34D399' }}>SSH :{activeStatus.ssh_local_port}</span>
          )}
          {activeStatus?.latency_ms != null && (
            <span>
              PING <strong style={{ color: '#34D399' }}>{activeStatus.latency_ms.toFixed(1)}ms</strong>
            </span>
          )}
          {activeStatus?.used_memory_bytes != null && (
            <span>
              MEM <strong style={{ color: 'var(--ink-primary)' }}>{formatBytes(activeStatus.used_memory_bytes)}</strong>
              {activeStatus.max_memory_bytes ? ` / ${formatBytes(activeStatus.max_memory_bytes)}` : ''}
            </span>
          )}
          {activeStatus?.redis_version && <span>Redis {activeStatus.redis_version}</span>}
          <button className="er-btn er-btn--sm" onClick={() => setPaletteOpen(true)} title="Command Palette (⌘K)">
            <Search size={12} /> ⌘K
          </button>
          <button className="er-btn er-btn--icon-sm" onClick={() => setSettingsOpen(true)} title={dict.settings}>
            <Settings size={13} />
          </button>
        </div>
      </header>

      {/* 2. Multi-Tab Workspace Bar */}
      <nav
        style={{
          background: 'var(--bg-tabbar)',
          borderBottom: '1px solid var(--border-graphite)',
          display: 'flex',
          alignItems: 'stretch',
          justifyContent: 'space-between',
          padding: '0 8px',
          overflow: 'hidden',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'stretch', overflowX: 'auto', minWidth: 0 }}>
          {tabs.map((tab) => {
            const isActive = tab.id === activeTabId;
            const accent = tab.keyType ? KEY_TYPE_SPECTRAL[tab.keyType].color : '#FACC15';
            return (
              <div
                key={tab.id}
                onClick={() => {
                  setActiveTabId(tab.id);
                  setActiveConnId(tab.connId);
                  setActiveDb(tab.db);
                  if (tab.kind === 'key' && tab.keyB64) {
                    void loadKeyDetail(tab.connId, tab.db, tab.keyB64);
                  } else {
                    void loadDiagnosticsData(tab.kind);
                  }
                }}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  padding: '0 12px',
                  cursor: 'pointer',
                  fontSize: 12,
                  fontFamily: 'var(--font-mono)',
                  color: isActive ? 'var(--ink-primary)' : 'var(--ink-muted)',
                  background: isActive ? 'var(--bg-elevated)' : 'transparent',
                  borderRight: '1px solid var(--border-subtle)',
                  borderTop: isActive ? `2px solid ${accent}` : '2px solid transparent',
                  whiteSpace: 'nowrap',
                }}
              >
                <span style={{ maxWidth: 200, overflow: 'hidden', textOverflow: 'ellipsis' }}>{tab.title}</span>
                <X
                  size={12}
                  style={{ opacity: 0.6 }}
                  onClick={(e) => {
                    e.stopPropagation();
                    setTabs((prev) => prev.filter((t) => t.id !== tab.id));
                    if (activeTabId === tab.id) {
                      const rest = tabs.filter((t) => t.id !== tab.id);
                      setActiveTabId(rest.length > 0 ? rest[rest.length - 1].id : null);
                    }
                  }}
                />
              </div>
            );
          })}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 4, padding: '0 6px', fontSize: 11, color: 'var(--ink-dim)', fontFamily: 'var(--font-mono)' }}>
          <button
            className="er-btn er-btn--sm"
            disabled={!activeConnId || activeStatus?.state !== 'connected'}
            title={!activeConnId || activeStatus?.state !== 'connected' ? 'Connect to a Redis server first' : dict.serverStatus}
            onClick={() => openWorkspaceTab('status', dict.serverStatus)}
          >
            <Server size={11} /> Status
          </button>
          <button
            className="er-btn er-btn--sm"
            disabled={!activeConnId || activeStatus?.state !== 'connected'}
            title={!activeConnId || activeStatus?.state !== 'connected' ? 'Connect to a Redis server first' : dict.slowLog}
            onClick={() => openWorkspaceTab('slowlog', dict.slowLog)}
          >
            <Clock size={11} /> SlowLog
          </button>
          <button
            className="er-btn er-btn--sm"
            disabled={!activeConnId || activeStatus?.state !== 'connected'}
            title={!activeConnId || activeStatus?.state !== 'connected' ? 'Connect to a Redis server first' : dict.memoryAnalysis}
            onClick={() => openWorkspaceTab('memory', 'Memory')}
          >
            <HardDrive size={11} /> Memory
          </button>
          <button
            className="er-btn er-btn--sm"
            disabled={!activeConnId || activeStatus?.state !== 'connected'}
            title={!activeConnId || activeStatus?.state !== 'connected' ? 'Connect to a Redis server first' : dict.hotKeys}
            onClick={() => openWorkspaceTab('hotkeys', dict.hotKeys)}
          >
            <Zap size={11} /> HotKeys
          </button>
        </div>
      </nav>

      {/* 3. Main 3-Pane Workspace */}
      <div style={{ display: 'grid', gridTemplateColumns: '248px 316px 1fr', overflow: 'hidden', minHeight: 0 }}>
        {/* Left: Calibrated Connection Rail */}
        <aside className="er-rail" style={{ display: 'flex', flexDirection: 'column', overflow: 'hidden', borderRight: '1px solid var(--border-graphite)' }}>
          <div className="er-pane-head" style={{ padding: '10px 12px', display: 'flex', justifyContent: 'space-between', alignItems: 'center', borderBottom: '1px solid var(--border-subtle)' }}>
            <span style={{ fontSize: 11, fontWeight: 600, letterSpacing: '0.08em', textTransform: 'uppercase', color: 'var(--ink-secondary)' }}>
              {dict.connections}
            </span>
            <div style={{ display: 'flex', gap: 4 }}>
              <button
                className="er-btn er-btn--sm"
                onClick={() => {
                  setEditingConn(emptyConnection());
                  setTestResult(null);
                  setConnModalOpen(true);
                }}
              >
                <Plus size={11} /> New
              </button>
            </div>
          </div>

          <div style={{ padding: '8px 10px', borderBottom: '1px solid var(--border-subtle)' }}>
            <div className="er-input-wrap" style={{ position: 'relative' }}>
              <input
                className="er-input"
                style={{ width: '100%', padding: '5px 8px' }}
                placeholder={dict.filterConnections}
                value={connFilter}
                onChange={(e) => setConnFilter(e.target.value)}
              />
            </div>
          </div>

          <div style={{ flex: 1, overflowY: 'auto', position: 'relative' }}>
            <div className="er-calibrated-axis" />
            {groupedConnections.map((grp) => (
              <div key={grp.label}>
                <div className="er-group-header">{grp.label}</div>
                {grp.items.map((conn) => {
                  const st = statuses[conn.id];
                  const isActive = conn.id === activeConnId;
                  const mark = conn.color_mark || getEnvColor(conn.environment, conn.read_only);
                  return (
                    <div
                      key={conn.id}
                      className={`er-conn-row ${isActive ? 'er-conn-row--active' : ''}`}
                      onClick={() => {
                        setActiveConnId(conn.id);
                        setActiveDb(conn.db);
                      }}
                      onDoubleClick={() => void handleConnectToggle(conn)}
                    >
                      <span className={tickClass(st, isActive, conn)} />
                      <span className="er-conn-color-strip" style={{ background: mark }} />
                      <div className="er-conn-main">
                        <div className="er-conn-title-row">
                          <span className="er-conn-name">{conn.name}</span>
                        </div>
                        <div className="er-conn-sub">
                          {conn.host}:{conn.port}
                          {conn.ssh?.enabled ? ' · SSH' : ''}
                          {conn.tls?.enabled ? ' · TLS' : ''}
                        </div>
                      </div>
                      <div className="er-conn-right">
                        <span style={{ fontFamily: 'var(--font-mono)', fontSize: 10, color: conn.read_only ? '#FACC15' : '#34D399' }}>
                          {conn.read_only ? 'RO' : `DB${conn.db}`}
                        </span>
                        <div className="er-conn-actions" style={{ display: 'flex', gap: 2 }}>
                          <button
                            className="er-btn er-btn--icon-sm"
                            title={st?.state === 'connected' ? 'Disconnect' : 'Connect'}
                            onClick={(e) => {
                              e.stopPropagation();
                              void handleConnectToggle(conn);
                            }}
                          >
                            {st?.state === 'connected' ? <Square size={10} /> : <Play size={10} />}
                          </button>
                          <button
                            className="er-btn er-btn--icon-sm"
                            title="Edit"
                            onClick={(e) => {
                              e.stopPropagation();
                              setEditingConn(structuredClone(conn));
                              setTestResult(null);
                              setConnModalOpen(true);
                            }}
                          >
                            <Settings size={10} />
                          </button>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            ))}
          </div>

          <div style={{ padding: '8px 10px', borderTop: '1px solid var(--border-subtle)', display: 'flex', gap: 6 }}>
            <button
              className="er-btn er-btn--sm"
              style={{ flex: 1, justifyContent: 'center' }}
              onClick={async () => {
                const json = await api.exportConnections();
                await navigator.clipboard.writeText(json);
                showNotice('ok', 'Connections JSON copied to clipboard');
              }}
            >
              <Download size={11} /> Export
            </button>
            <button
              className="er-btn er-btn--sm"
              style={{ flex: 1, justifyContent: 'center' }}
              onClick={async () => {
                const txt = window.prompt('Paste Connections JSON to import:');
                if (!txt) return;
                try {
                  await api.importConnections(txt);
                  setConnections(await api.listConnections());
                  showNotice('ok', 'Connections imported');
                } catch (e) {
                  showNotice('danger', String(e));
                }
              }}
            >
              <Upload size={11} /> Import
            </button>
          </div>
        </aside>

        {/* Middle: Key Explorer Pane */}
        <section className="er-explorer" style={{ display: 'flex', flexDirection: 'column', overflow: 'hidden', borderRight: '1px solid var(--border-graphite)' }}>
          <div className="er-explorer-controls">
            <form
              style={{ display: 'flex', gap: 6 }}
              onSubmit={(e) => {
                e.preventDefault();
                if (activeConnId) void runScan(activeConnId, activeDb, scanPattern, '0', false, false);
              }}
            >
              <input
                className="er-input"
                style={{ flex: 1, padding: '5px 8px', fontFamily: 'var(--font-mono)' }}
                placeholder={dict.scanPlaceholder}
                list="scan-history-list"
                value={scanPattern}
                onChange={(e) => setScanPattern(e.target.value)}
              />
              <datalist id="scan-history-list">
                {scanHistory.map((h) => (
                  <option key={h} value={h} />
                ))}
              </datalist>
              <button className="er-btn er-btn--sm" type="submit" disabled={!activeConnId || isScanning}>
                <RefreshCw size={12} />
              </button>
            </form>

            <div className="er-explorer-meta-row">
              <span style={{ fontFamily: 'var(--font-mono)', fontSize: 11, color: 'var(--ink-secondary)', fontVariantNumeric: 'tabular-nums' }}>
                {keys.length.toLocaleString()} / {totalDbKeys.toLocaleString()} keys
              </span>
              <div style={{ display: 'flex', gap: 4 }}>
                <button
                  className={`er-btn er-btn--sm ${viewMode === 'tree' ? 'er-btn--active' : ''}`}
                  onClick={() => setViewMode('tree')}
                >
                  {dict.treeView}
                </button>
                <button
                  className={`er-btn er-btn--sm ${viewMode === 'flat' ? 'er-btn--active' : ''}`}
                  onClick={() => setViewMode('flat')}
                >
                  {dict.flatView}
                </button>
                <button
                  className="er-btn er-btn--sm"
                  disabled={!activeConn || activeConn.read_only}
                  title={activeConn?.read_only ? dict.readOnlyLocked : dict.newKey}
                  onClick={() => setNewKeyModalOpen(true)}
                >
                  <Plus size={11} />
                </button>
              </div>
            </div>
          </div>

          <div className="er-key-list" style={{ flex: 1, overflowY: 'auto' }}>
            {activeStatus?.state !== 'connected' ? (
              <div className="er-empty-state" style={{ padding: 24, textAlign: 'center', color: 'var(--ink-muted)' }}>
                <Database size={22} style={{ opacity: 0.4, marginBottom: 8 }} />
                <div>Double-click or press Play on a connection to scan keys.</div>
              </div>
            ) : keys.length === 0 ? (
              <div className="er-empty-state" style={{ padding: 24, textAlign: 'center', color: 'var(--ink-muted)' }}>
                No keys matched "{scanPattern}" in DB {activeDb}.
              </div>
            ) : viewMode === 'tree' ? (
              renderTree(treeRoot)
            ) : (
              keys.map((item) => {
                const meta = KEY_TYPE_SPECTRAL[item.key_type] ?? KEY_TYPE_SPECTRAL.unknown;
                const isSelected = selectedKeyB64 === item.key_b64;
                return (
                  <div
                    key={item.key_b64}
                    className={`er-key-row ${isSelected ? 'er-key-row--active' : ''}`}
                    style={{ borderLeft: `2px solid ${meta.color}`, paddingLeft: 10 }}
                    onClick={() => {
                      if (multiSelectMode) {
                        setCheckedKeys((prev) => {
                          const next = new Set(prev);
                          if (next.has(item.key_b64)) next.delete(item.key_b64);
                          else next.add(item.key_b64);
                          return next;
                        });
                      } else if (activeConnId) {
                        void loadKeyDetail(activeConnId, activeDb, item.key_b64);
                      }
                    }}
                  >
                    <span style={{ fontFamily: 'var(--font-mono)', fontSize: 10, fontWeight: 600, color: meta.color, width: 34, flexShrink: 0 }}>
                      {meta.tag}
                    </span>
                    <span className="er-key-name" title={item.key}>
                      {item.key}
                    </span>
                    <span className="er-key-ttl">{formatTtl(item.ttl_secs)}</span>
                  </div>
                );
              })
            )}
          </div>

          <div className="er-explorer-footer">
            <div style={{ display: 'flex', gap: 4 }}>
              {!scanFinished && (
                <>
                  <button
                    className="er-btn er-btn--sm"
                    disabled={isScanning}
                    onClick={() => activeConnId && void runScan(activeConnId, activeDb, scanPattern, scanCursor, false, true)}
                  >
                    {dict.scanNext}
                  </button>
                  <button
                    className="er-btn er-btn--sm"
                    disabled={isScanning}
                    onClick={() => activeConnId && void runScan(activeConnId, activeDb, scanPattern, scanCursor, true, true)}
                  >
                    {dict.loadAll}
                  </button>
                </>
              )}
            </div>
            <div style={{ display: 'flex', gap: 4 }}>
              <button
                className={`er-btn er-btn--sm ${multiSelectMode ? 'er-btn--active' : ''}`}
                onClick={() => {
                  setMultiSelectMode((v) => !v);
                  setCheckedKeys(new Set());
                }}
              >
                {dict.batchSelect}
              </button>
              {multiSelectMode && checkedKeys.size > 0 && (
                <button className="er-btn er-btn--sm er-btn--danger" onClick={handleBatchDelete}>
                  <Trash2 size={11} /> {checkedKeys.size}
                </button>
              )}
            </div>
          </div>
        </section>

        {/* Right: Main Inspector + Split Diagnostics Drawer */}
        <div className="er-main-col" style={{ display: 'flex', flexDirection: 'column', overflow: 'hidden', minHeight: 0 }}>
          {notice && (
            <div className={`er-notice er-notice--${notice.kind}`} style={{ margin: '6px 14px 0' }}>
              <span>{notice.text}</span>
              <X size={12} style={{ cursor: 'pointer' }} onClick={() => setNotice(null)} />
            </div>
          )}

          {/* Main Tab Content */}
          <div className="er-main-content" style={{ flex: 1, overflowY: 'auto', minHeight: 0 }}>
            {activeTab?.kind === 'status' && serverStatus ? (
              <div style={{ padding: 16 }}>
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 10, marginBottom: 16 }}>
                  {[
                    { label: 'Version / Role', value: `${serverStatus.redis_version} (${serverStatus.role})` },
                    { label: 'Ops / Sec', value: serverStatus.ops_per_sec.toLocaleString() },
                    { label: 'Used Memory', value: serverStatus.used_memory_human },
                    { label: 'Clients / Uptime', value: `${serverStatus.connected_clients} / ${formatDuration(serverStatus.uptime_secs)}` },
                  ].map((m) => (
                    <div key={m.label} style={{ background: 'var(--bg-rail)', border: '1px solid var(--border-graphite)', padding: '10px 12px' }}>
                      <div style={{ fontSize: 10.5, color: 'var(--ink-muted)', textTransform: 'uppercase', letterSpacing: '0.06em' }}>{m.label}</div>
                      <div style={{ fontFamily: 'var(--font-mono)', fontSize: 15, fontWeight: 600, marginTop: 4 }}>{m.value}</div>
                    </div>
                  ))}
                </div>
                <h3 style={{ fontFamily: 'var(--font-rank)', fontSize: 13, marginBottom: 8 }}>Keyspace</h3>
                <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                  <thead>
                    <tr style={{ borderBottom: '1px solid var(--border-graphite)', color: 'var(--ink-muted)', textAlign: 'left' }}>
                      <th style={{ padding: 6 }}>DB</th>
                      <th style={{ padding: 6 }}>Keys</th>
                      <th style={{ padding: 6 }}>Expires</th>
                      <th style={{ padding: 6 }}>Avg TTL (ms)</th>
                    </tr>
                  </thead>
                  <tbody>
                    {serverStatus.keyspace.map((ks) => (
                      <tr key={ks.db} style={{ borderBottom: '1px solid var(--border-subtle)' }}>
                        <td style={{ padding: 6 }}>DB {ks.db}{ks.alias ? ` (${ks.alias})` : ''}</td>
                        <td style={{ padding: 6 }}>{ks.keys.toLocaleString()}</td>
                        <td style={{ padding: 6 }}>{ks.expires.toLocaleString()}</td>
                        <td style={{ padding: 6 }}>{ks.avg_ttl_ms.toLocaleString()}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : activeTab?.kind === 'slowlog' ? (
              <div style={{ padding: 16 }}>
                <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 10 }}>
                  <h3 style={{ fontFamily: 'var(--font-rank)', fontSize: 14 }}>SlowLog ({slowLog.length})</h3>
                  <button className="er-btn er-btn--sm" onClick={() => void loadDiagnosticsData('slowlog')}><RefreshCw size={12} /> Refresh</button>
                </div>
                <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                  <thead>
                    <tr style={{ borderBottom: '1px solid var(--border-graphite)', color: 'var(--ink-muted)', textAlign: 'left' }}>
                      <th style={{ padding: 6 }}>ID</th>
                      <th style={{ padding: 6 }}>Duration</th>
                      <th style={{ padding: 6 }}>Command</th>
                      <th style={{ padding: 6 }}>Client</th>
                    </tr>
                  </thead>
                  <tbody>
                    {slowLog.map((s) => (
                      <tr key={s.id} style={{ borderBottom: '1px solid var(--border-subtle)' }}>
                        <td style={{ padding: 6 }}>#{s.id}</td>
                        <td style={{ padding: 6, color: '#FB923C' }}>{(s.duration_us / 1000).toFixed(2)} ms</td>
                        <td style={{ padding: 6 }}>{s.command}</td>
                        <td style={{ padding: 6, color: 'var(--ink-muted)' }}>{s.client_addr}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : activeTab?.kind === 'memory' && memoryData ? (
              <div style={{ padding: 16 }}>
                <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 12 }}>
                  <span style={{ fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                    Scanned {memoryData.scanned_keys.toLocaleString()} keys · Total {formatBytes(memoryData.total_bytes)}
                  </span>
                  <button className="er-btn er-btn--sm" onClick={() => void loadDiagnosticsData('memory')}><RefreshCw size={12} /> Re-scan</button>
                </div>
                {memoryData.folders.slice(0, 12).map((f) => {
                  const pct = memoryData.total_bytes > 0 ? (f.total_bytes / memoryData.total_bytes) * 100 : 0;
                  return (
                    <div key={f.prefix} style={{ marginBottom: 8 }}>
                      <div style={{ display: 'flex', justifyContent: 'space-between', fontFamily: 'var(--font-mono)', fontSize: 11.5, marginBottom: 3 }}>
                        <span>{f.prefix} ({f.key_count})</span>
                        <span>{formatBytes(f.total_bytes)} ({pct.toFixed(1)}%)</span>
                      </div>
                      <div className="er-bar-track"><div className="er-bar-fill" style={{ width: `${Math.max(2, pct)}%` }} /></div>
                    </div>
                  );
                })}
              </div>
            ) : activeTab?.kind === 'hotkeys' ? (
              <div style={{ padding: 16 }}>
                <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 10 }}>
                  <h3 style={{ fontFamily: 'var(--font-rank)', fontSize: 14 }}>HotKeys ({hotKeys.length})</h3>
                  <button className="er-btn er-btn--sm" onClick={() => void loadDiagnosticsData('hotkeys')}><RefreshCw size={12} /> Scan</button>
                </div>
                <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                  <thead>
                    <tr style={{ borderBottom: '1px solid var(--border-graphite)', color: 'var(--ink-muted)', textAlign: 'left' }}>
                      <th style={{ padding: 6 }}>Type</th>
                      <th style={{ padding: 6 }}>Key</th>
                      <th style={{ padding: 6 }}>LFU Freq</th>
                      <th style={{ padding: 6 }}>Idle (s)</th>
                      <th style={{ padding: 6 }}>Size</th>
                    </tr>
                  </thead>
                  <tbody>
                    {hotKeys.map((h) => (
                      <tr key={h.key} style={{ borderBottom: '1px solid var(--border-subtle)' }}>
                        <td style={{ padding: 6, color: KEY_TYPE_SPECTRAL[h.key_type]?.color }}>{KEY_TYPE_SPECTRAL[h.key_type]?.tag}</td>
                        <td style={{ padding: 6 }}>{h.key}</td>
                        <td style={{ padding: 6 }}>{h.lfu_freq ?? '—'}</td>
                        <td style={{ padding: 6 }}>{h.idle_secs ?? '—'}</td>
                        <td style={{ padding: 6 }}>{formatBytes(h.bytes)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : loadingDetail ? (
              <div className="er-empty-state" style={{ padding: 32, textAlign: 'center', color: 'var(--ink-muted)' }}>
                Loading key payload...
              </div>
            ) : !keyDetail ? (
              <div className="er-empty-state" style={{ padding: 48, textAlign: 'center', color: 'var(--ink-muted)' }}>
                <Activity size={26} style={{ opacity: 0.35, marginBottom: 10 }} />
                <div>{dict.noKeySelected}</div>
              </div>
            ) : (
              <div style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
                {/* Key Header */}
                <div className="er-inspector-header">
                  <div className="er-inspector-title-group" style={{ minWidth: 0 }}>
                    <span
                      style={{
                        borderLeft: `2px solid ${KEY_TYPE_SPECTRAL[keyDetail.key_type].color}`,
                        padding: '2px 7px',
                        fontFamily: 'var(--font-mono)',
                        fontSize: 11,
                        fontWeight: 600,
                        color: KEY_TYPE_SPECTRAL[keyDetail.key_type].color,
                        background: 'var(--bg-input)',
                      }}
                    >
                      {KEY_TYPE_SPECTRAL[keyDetail.key_type].tag}
                    </span>
                    <span className="er-inspector-key-name">{keyDetail.key}</span>
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                    <input
                      className="er-input"
                      style={{ width: 76, padding: '3px 6px', fontFamily: 'var(--font-mono)', fontSize: 11.5 }}
                      placeholder="TTL (s)"
                      value={ttlDraft}
                      onChange={(e) => setTtlDraft(e.target.value)}
                      disabled={activeConn?.read_only}
                    />
                    <button className="er-btn er-btn--sm" onClick={handleSetTtl} disabled={activeConn?.read_only}>
                      TTL
                    </button>
                    <button
                      className="er-btn er-btn--sm"
                      onClick={() => {
                        void navigator.clipboard.writeText(keyDetail.key);
                        showNotice('ok', 'Key name copied');
                      }}
                    >
                      <Copy size={11} />
                    </button>
                    <button
                      className="er-btn er-btn--sm"
                      onClick={() => activeConnId && void loadKeyDetail(activeConnId, activeDb, keyDetail.key_b64)}
                    >
                      <RefreshCw size={11} />
                    </button>
                    <button
                      className="er-btn er-btn--sm er-btn--danger"
                      disabled={activeConn?.read_only}
                      title={activeConn?.read_only ? dict.readOnlyLocked : dict.deleteKey}
                      onClick={handleDeleteCurrentKey}
                    >
                      <Trash2 size={11} />
                    </button>
                  </div>
                </div>

                {/* Spec Strip */}
                <div style={{ display: 'flex', gap: 18, padding: '6px 16px', background: 'var(--bg-header)', borderBottom: '1px solid var(--border-subtle)', fontFamily: 'var(--font-mono)', fontSize: 11, color: 'var(--ink-secondary)', fontVariantNumeric: 'tabular-nums' }}>
                  <span>TTL <strong style={{ color: '#FACC15' }}>{formatTtl(keyDetail.ttl_secs)}</strong></span>
                  <span>MEM <strong style={{ color: 'var(--ink-primary)' }}>{formatBytes(keyDetail.memory_bytes)}</strong></span>
                  <span>ENC <strong style={{ color: '#38BDF8' }}>{keyDetail.encoding ?? '—'}</strong></span>
                  <span>IDLE <strong>{keyDetail.idle_time_secs ?? '—'}s</strong></span>
                  {keyDetail.value.kind === 'hash' && <span>FIELDS <strong>{keyDetail.value.total_len}</strong></span>}
                  {keyDetail.value.kind === 'list' && <span>LEN <strong>{keyDetail.value.total_len}</strong></span>}
                  {keyDetail.value.kind === 'set' && <span>MEMBERS <strong>{keyDetail.value.total_len}</strong></span>}
                  {keyDetail.value.kind === 'zset' && <span>MEMBERS <strong>{keyDetail.value.total_len}</strong></span>}
                  {keyDetail.value.kind === 'stream' && <span>ENTRIES <strong>{keyDetail.value.total_len}</strong></span>}
                </div>

                {/* Decoder Pipeline Ribbon for String */}
                {keyDetail.value.kind === 'string' && (
                  <div className="er-decoder-ribbon">
                    <div className="er-decoder-steps">
                      <span style={{ fontSize: 10.5, letterSpacing: '0.08em', color: 'var(--ink-muted)', marginRight: 6 }}>DECODER</span>
                      {decodeRes?.steps.map((step, idx) => (
                        <React.Fragment key={idx}>
                          {idx > 0 && <span style={{ color: 'var(--ink-dim)' }}>→</span>}
                          <span className={`er-decoder-step ${step.active ? (idx === decodeRes.steps.length - 1 ? 'er-decoder-step--active' : 'er-decoder-step--cyan') : ''}`}>
                            {step.label} {step.meta ? `(${step.meta})` : ''}
                          </span>
                        </React.Fragment>
                      ))}
                    </div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                      <select
                        value={decoderKind}
                        onChange={(e) => setDecoderKind(e.target.value as DecoderKind)}
                        style={{ padding: '3px 8px', fontFamily: 'var(--font-mono)', fontSize: 11 }}
                      >
                        {DECODER_OPTIONS.map((o) => (
                          <option key={o.value} value={o.value}>{o.label}</option>
                        ))}
                      </select>
                      <button
                        className="er-btn er-btn--sm"
                        onClick={() => {
                          void navigator.clipboard.writeText(editValue);
                          showNotice('ok', 'Decoded value copied');
                        }}
                      >
                        <Copy size={11} /> Copy
                      </button>
                      <button
                        className="er-btn er-btn--sm er-btn--primary"
                        disabled={activeConn?.read_only}
                        onClick={handleSaveValue}
                      >
                        {dict.saveChanges}
                      </button>
                    </div>
                  </div>
                )}

                {/* Value Body by Data Type */}
                <div style={{ flex: 1, overflowY: 'auto', padding: 14 }}>
                  {keyDetail.value.kind === 'string' && (
                    decodeRes?.output_format === 'json' && activeConn?.read_only ? (
                      <div className="er-code-well">
                        <pre className="er-code-pre">{jsonHighlight(editValue)}</pre>
                      </div>
                    ) : (
                      <textarea
                        value={editValue}
                        onChange={(e) => setEditValue(e.target.value)}
                        readOnly={activeConn?.read_only}
                        style={{
                          width: '100%',
                          height: '100%',
                          minHeight: 220,
                          padding: 12,
                          fontFamily: 'var(--font-mono)',
                          fontSize: 12.5,
                          lineHeight: 1.6,
                          resize: 'none',
                        }}
                      />
                    )
                  )}

                  {keyDetail.value.kind === 'rejson' && (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 8, height: '100%' }}>
                      <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
                        <button className="er-btn er-btn--sm er-btn--primary" disabled={activeConn?.read_only} onClick={handleSaveValue}>
                          {dict.saveChanges} JSON
                        </button>
                      </div>
                      <textarea
                        value={editValue}
                        onChange={(e) => setEditValue(e.target.value)}
                        readOnly={activeConn?.read_only}
                        style={{ flex: 1, minHeight: 220, padding: 12, fontFamily: 'var(--font-mono)', fontSize: 12.5 }}
                      />
                    </div>
                  )}

                  {keyDetail.value.kind === 'hash' && (
                    <div>
                      <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 8 }}>
                        <input
                          className="er-input"
                          style={{ width: 240, padding: '4px 8px', fontFamily: 'var(--font-mono)' }}
                          placeholder="Filter hash fields..."
                          value={fieldFilter}
                          onChange={(e) => setFieldFilter(e.target.value)}
                        />
                        <span style={{ fontSize: 11, color: 'var(--ink-muted)', fontFamily: 'var(--font-mono)' }}>
                          Redis 7.4 Field TTL supported
                        </span>
                      </div>
                      <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                        <thead>
                          <tr style={{ borderBottom: '1px solid var(--border-graphite)', color: 'var(--ink-muted)', textAlign: 'left' }}>
                            <th style={{ padding: 6 }}>Field</th>
                            <th style={{ padding: 6 }}>Value</th>
                            <th style={{ padding: 6, width: 90 }}>Field TTL</th>
                          </tr>
                        </thead>
                        <tbody>
                          {keyDetail.value.fields
                            .filter((f) => !fieldFilter || f.field.includes(fieldFilter) || f.utf8_preview.includes(fieldFilter))
                            .map((f) => (
                              <tr key={f.field_b64} style={{ borderBottom: '1px solid var(--border-subtle)' }}>
                                <td style={{ padding: 6, color: '#FACC15' }}>{f.field}</td>
                                <td style={{ padding: 6, wordBreak: 'break-all' }}>{f.utf8_preview}</td>
                                <td style={{ padding: 6, color: 'var(--ink-secondary)' }}>{f.ttl_secs != null ? formatTtl(f.ttl_secs) : '—'}</td>
                              </tr>
                            ))}
                        </tbody>
                      </table>
                    </div>
                  )}

                  {keyDetail.value.kind === 'list' && (
                    <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                      <thead>
                        <tr style={{ borderBottom: '1px solid var(--border-graphite)', color: 'var(--ink-muted)', textAlign: 'left' }}>
                          <th style={{ padding: 6, width: 64 }}>Index</th>
                          <th style={{ padding: 6 }}>Value</th>
                          <th style={{ padding: 6, width: 70 }}>Bytes</th>
                        </tr>
                      </thead>
                      <tbody>
                        {keyDetail.value.items.map((it) => (
                          <tr key={it.index} style={{ borderBottom: '1px solid var(--border-subtle)' }}>
                            <td style={{ padding: 6, color: '#38BDF8' }}>{it.index}</td>
                            <td style={{ padding: 6, wordBreak: 'break-all' }}>{it.utf8_preview}</td>
                            <td style={{ padding: 6, color: 'var(--ink-muted)' }}>{it.byte_len}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  )}

                  {keyDetail.value.kind === 'set' && (
                    <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                      <thead>
                        <tr style={{ borderBottom: '1px solid var(--border-graphite)', color: 'var(--ink-muted)', textAlign: 'left' }}>
                          <th style={{ padding: 6 }}>Member</th>
                          <th style={{ padding: 6, width: 80 }}>Bytes</th>
                        </tr>
                      </thead>
                      <tbody>
                        {keyDetail.value.members.map((m, i) => (
                          <tr key={i} style={{ borderBottom: '1px solid var(--border-subtle)' }}>
                            <td style={{ padding: 6, wordBreak: 'break-all' }}>{m.utf8_preview}</td>
                            <td style={{ padding: 6, color: 'var(--ink-muted)' }}>{m.byte_len}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  )}

                  {keyDetail.value.kind === 'zset' && (
                    <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                      <thead>
                        <tr style={{ borderBottom: '1px solid var(--border-graphite)', color: 'var(--ink-muted)', textAlign: 'left' }}>
                          <th style={{ padding: 6, width: 110 }}>Score</th>
                          <th style={{ padding: 6 }}>Member</th>
                        </tr>
                      </thead>
                      <tbody>
                        {keyDetail.value.members.map((m) => (
                          <tr key={m.member_b64} style={{ borderBottom: '1px solid var(--border-subtle)' }}>
                            <td style={{ padding: 6, color: '#FB923C' }}>{m.score}</td>
                            <td style={{ padding: 6, wordBreak: 'break-all' }}>{m.member}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  )}

                  {keyDetail.value.kind === 'stream' && (
                    <div>
                      <div style={{ display: 'flex', gap: 6, marginBottom: 10 }}>
                        <button className={`er-btn er-btn--sm ${streamSubTab === 'entries' ? 'er-btn--active' : ''}`} onClick={() => setStreamSubTab('entries')}>
                          Entries ({keyDetail.value.entries.length})
                        </button>
                        <button className={`er-btn er-btn--sm ${streamSubTab === 'groups' ? 'er-btn--active' : ''}`} onClick={() => setStreamSubTab('groups')}>
                          Consumer Groups ({keyDetail.value.groups.length})
                        </button>
                      </div>
                      {streamSubTab === 'entries' ? (
                        <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                          <thead>
                            <tr style={{ borderBottom: '1px solid var(--border-graphite)', color: 'var(--ink-muted)', textAlign: 'left' }}>
                              <th style={{ padding: 6, width: 170 }}>Entry ID</th>
                              <th style={{ padding: 6 }}>Fields</th>
                            </tr>
                          </thead>
                          <tbody>
                            {keyDetail.value.entries.map((en) => (
                              <tr key={en.id} style={{ borderBottom: '1px solid var(--border-subtle)' }}>
                                <td style={{ padding: 6, color: '#A78BFA' }}>{en.id}</td>
                                <td style={{ padding: 6 }}>{JSON.stringify(Object.fromEntries(en.fields))}</td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      ) : (
                        <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                          <thead>
                            <tr style={{ borderBottom: '1px solid var(--border-graphite)', color: 'var(--ink-muted)', textAlign: 'left' }}>
                              <th style={{ padding: 6 }}>Group</th>
                              <th style={{ padding: 6 }}>Consumers</th>
                              <th style={{ padding: 6 }}>Pending</th>
                              <th style={{ padding: 6 }}>Last Delivered ID</th>
                            </tr>
                          </thead>
                          <tbody>
                            {keyDetail.value.groups.map((g) => (
                              <tr key={g.name} style={{ borderBottom: '1px solid var(--border-subtle)' }}>
                                <td style={{ padding: 6, color: '#A78BFA' }}>{g.name}</td>
                                <td style={{ padding: 6 }}>{g.consumers}</td>
                                <td style={{ padding: 6 }}>{g.pending}</td>
                                <td style={{ padding: 6 }}>{g.last_delivered_id}</td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      )}
                    </div>
                  )}

                  {keyDetail.value.kind === 'timeseries' && (
                    <div className="er-code-well">
                      <pre className="er-code-pre">{jsonHighlight(JSON.stringify(keyDetail.value, null, 2))}</pre>
                    </div>
                  )}

                  {(keyDetail.value.kind === 'vector' || keyDetail.value.kind === 'array' || keyDetail.value.kind === 'empty') && (
                    <div className="er-code-well">
                      <pre className="er-code-pre">{jsonHighlight(JSON.stringify(keyDetail.value, null, 2))}</pre>
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>

          {/* Bottom Split Diagnostics Drawer */}
          <div className="er-diagnostics-drawer" style={{ height: diagOpen ? 210 : 32, display: 'flex', flexDirection: 'column', borderTop: '1px solid var(--border-graphite)', background: 'var(--bg-header)' }}>
            <div className="er-diag-tabs">
              <div className="er-diag-tab-list">
                {(
                  [
                    ['cli', dict.cli],
                    ['log', dict.commandLog],
                    ['monitor', dict.monitor],
                    ['pubsub', dict.pubSub],
                    ['slowlog', dict.slowLog],
                  ] as [DiagTabKind, string][]
                ).map(([id, label]) => (
                  <button
                    key={id}
                    className={`er-diag-tab ${diagTab === id ? 'er-diag-tab--active' : ''}`}
                    onClick={() => {
                      setDiagTab(id);
                      setDiagOpen(true);
                      void loadDiagnosticsData(id);
                    }}
                  >
                    {label}
                  </button>
                ))}
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexShrink: 0 }}>
                {activeConn?.read_only && (
                  <span style={{ fontFamily: 'var(--font-mono)', fontSize: 10, color: '#FACC15', letterSpacing: '0.06em' }}>
                    READ-ONLY SAFE MODE
                  </span>
                )}
                <button className="er-btn er-btn--icon-sm" onClick={() => setDiagOpen((v) => !v)}>
                  <ChevronDown size={12} style={{ transform: diagOpen ? 'none' : 'rotate(180deg)' }} />
                </button>
              </div>
            </div>

            {diagOpen && (
              <div className="er-diag-body" style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden', padding: '8px 14px', fontFamily: 'var(--font-mono)', fontSize: 12 }}>
                {diagTab === 'cli' && (
                  <>
                    <div style={{ flex: 1, overflowY: 'auto', lineHeight: 1.55 }}>
                      {cliLines.map((l, i) => (
                        <div key={i} style={{ marginBottom: 6 }}>
                          <div>
                            <span style={{ color: '#FACC15' }}>{activeConn?.name ?? 'redis'}:{activeDb}&gt;</span> {l.cmd}
                            <span style={{ color: 'var(--ink-dim)', marginLeft: 8, fontSize: 11 }}>{l.ms.toFixed(1)} ms</span>
                          </div>
                          <pre style={{ margin: '2px 0 0 14px', color: l.ro ? '#FACC15' : l.err ? '#F87171' : '#9CA3AF', whiteSpace: 'pre-wrap' }}>
                            {l.out}
                          </pre>
                        </div>
                      ))}
                    </div>
                    {cliSuggestion && (
                      <div style={{ fontSize: 10.5, color: 'var(--ink-dim)', paddingBottom: 3 }}>
                        {cliSuggestion.name} — {cliSuggestion.signatures[0]}
                      </div>
                    )}
                    <form onSubmit={handleExecuteCli} style={{ display: 'flex', alignItems: 'center', gap: 8, borderTop: '1px solid var(--border-subtle)', paddingTop: 6 }}>
                      <Terminal size={12} style={{ color: '#FACC15', flexShrink: 0 }} />
                      <span style={{ color: '#FACC15', whiteSpace: 'nowrap' }}>{activeConn?.name ?? 'redis'}:{activeDb}&gt;</span>
                      <input
                        ref={cliInputRef}
                        style={{ flex: 1, background: 'transparent', border: 'none', color: 'var(--ink-primary)', fontFamily: 'var(--font-mono)', fontSize: 12, padding: 0 }}
                        placeholder={activeConn?.read_only ? 'Type Redis command (writes blocked in READ-ONLY)...' : 'Type Redis command...'}
                        value={cliInput}
                        onChange={(e) => setCliInput(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === 'ArrowUp' && cliHistory.length > 0) {
                            e.preventDefault();
                            const next = Math.min(cliHistIdx + 1, cliHistory.length - 1);
                            setCliHistIdx(next);
                            setCliInput(cliHistory[next]);
                          } else if (e.key === 'ArrowDown') {
                            e.preventDefault();
                            const next = cliHistIdx - 1;
                            setCliHistIdx(next);
                            setCliInput(next >= 0 ? cliHistory[next] : '');
                          }
                        }}
                      />
                    </form>
                  </>
                )}

                {diagTab === 'log' && (
                  <div style={{ flex: 1, overflowY: 'auto' }}>
                    {commandLogs.map((l) => (
                      <div key={l.id} style={{ display: 'flex', gap: 12, padding: '2px 0', borderBottom: '1px solid var(--border-subtle)' }}>
                        <span style={{ color: 'var(--ink-dim)' }}>{new Date(l.timestamp_ms).toLocaleTimeString()}</span>
                        <span style={{ color: l.ok ? '#34D399' : '#F87171', width: 42 }}>{l.ok ? 'OK' : 'ERR'}</span>
                        <span style={{ color: 'var(--ink-secondary)', width: 120, overflow: 'hidden', textOverflow: 'ellipsis' }}>{l.conn_name}</span>
                        <span style={{ flex: 1, color: 'var(--ink-primary)' }}>{l.command}</span>
                        <span style={{ color: 'var(--ink-muted)' }}>{l.duration_ms.toFixed(1)} ms</span>
                      </div>
                    ))}
                  </div>
                )}

                {diagTab === 'monitor' && (
                  <div style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
                    <div style={{ display: 'flex', gap: 8, marginBottom: 6 }}>
                      <button
                        className="er-btn er-btn--sm"
                        onClick={async () => {
                          if (!activeConnId) return;
                          if (monitorRunning) {
                            await api.stopMonitor(activeConnId);
                            setMonitorRunning(false);
                          } else {
                            await api.startMonitor(activeConnId);
                            setMonitorRunning(true);
                          }
                        }}
                      >
                        {monitorRunning ? 'Stop Monitor' : 'Start Monitor'}
                      </button>
                      <button className="er-btn er-btn--sm" onClick={() => setMonitorLines([])}>Clear</button>
                    </div>
                    <div style={{ flex: 1, overflowY: 'auto' }}>
                      {monitorLines.map((m, i) => (
                        <div key={i} style={{ padding: '1px 0' }}>
                          <span style={{ color: 'var(--ink-dim)', marginRight: 8 }}>{m.ts}</span>
                          <span>{m.line}</span>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {diagTab === 'pubsub' && (
                  <div style={{ display: 'flex', flexDirection: 'column', height: '100%', gap: 6 }}>
                    <div style={{ display: 'flex', gap: 6 }}>
                      <input className="er-input" style={{ flex: 1, padding: '3px 6px' }} value={pubsubChannels} onChange={(e) => setPubsubChannels(e.target.value)} placeholder="Channels (comma separated)" />
                      <button
                        className="er-btn er-btn--sm"
                        onClick={async () => {
                          if (!activeConnId) return;
                          if (pubsubSubscribed) {
                            await api.unsubscribePubSub(activeConnId, []);
                            setPubsubSubscribed(false);
                          } else {
                            await api.subscribePubSub(activeConnId, pubsubChannels.split(',').map((s) => s.trim()).filter(Boolean));
                            setPubsubSubscribed(true);
                          }
                        }}
                      >
                        {pubsubSubscribed ? 'Unsubscribe' : 'Subscribe'}
                      </button>
                      <input className="er-input" style={{ width: 130, padding: '3px 6px' }} value={pubsubPubChannel} onChange={(e) => setPubsubPubChannel(e.target.value)} />
                      <input className="er-input" style={{ width: 160, padding: '3px 6px' }} value={pubsubPubMsg} onChange={(e) => setPubsubPubMsg(e.target.value)} placeholder="Message..." />
                      <button
                        className="er-btn er-btn--sm"
                        disabled={activeConn?.read_only}
                        onClick={async () => {
                          if (!activeConnId || !pubsubPubMsg) return;
                          await api.publishPubSub(activeConnId, pubsubPubChannel, pubsubPubMsg);
                          setPubsubPubMsg('');
                        }}
                      >
                        Publish
                      </button>
                    </div>
                    <div style={{ flex: 1, overflowY: 'auto' }}>
                      {pubsubMessages.map((m, i) => (
                        <div key={i}><span style={{ color: '#A78BFA' }}>[{m.ch}]</span> {m.payload}</div>
                      ))}
                    </div>
                  </div>
                )}

                {diagTab === 'slowlog' && (
                  <div style={{ flex: 1, overflowY: 'auto' }}>
                    {slowLog.map((s) => (
                      <div key={s.id} style={{ display: 'flex', gap: 12, padding: '2px 0', borderBottom: '1px solid var(--border-subtle)' }}>
                        <span style={{ color: 'var(--ink-dim)' }}>#{s.id}</span>
                        <span style={{ color: '#FB923C', width: 72 }}>{(s.duration_us / 1000).toFixed(2)} ms</span>
                        <span style={{ flex: 1 }}>{s.command}</span>
                        <span style={{ color: 'var(--ink-muted)' }}>{s.client_addr}</span>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* 4. Status Footer */}
      <footer style={{ background: '#0E1013', borderTop: '1px solid var(--border-graphite)', padding: '0 14px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontFamily: 'var(--font-mono)', fontSize: 10.5, color: 'var(--ink-dim)' }}>
        <span>⌘K Command Palette · ⌘R Refresh · {isTauriRuntime() ? 'Tauri Native Core' : 'Axum Web Mode'}</span>
        <span>Emission Rail · redis-rust v0.1.0</span>
      </footer>

      {/* Connection Modal */}
      {connModalOpen && (
        <div className="er-modal-backdrop" onClick={() => setConnModalOpen(false)}>
          <div
            className="er-modal er-modal--wide"
            role="dialog"
            aria-modal="true"
            aria-label={editingConn.id ? 'Edit Connection' : dict.newConnection}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="er-modal-head">
              <span className="er-modal-title">{editingConn.id ? 'Edit Connection' : dict.newConnection}</span>
              <X size={15} style={{ cursor: 'pointer' }} onClick={() => setConnModalOpen(false)} />
            </div>
            <div className="er-modal-body">
              <div className="er-form-grid">
                <label className="er-field">
                  <span className="er-field-label">Name</span>
                  <input className="er-input" style={{ padding: '6px 8px' }} value={editingConn.name} onChange={(e) => setEditingConn({ ...editingConn, name: e.target.value })} />
                </label>
                <label className="er-field">
                  <span className="er-field-label">Environment</span>
                  <select style={{ padding: '6px 8px' }} value={editingConn.environment} onChange={(e) => setEditingConn({ ...editingConn, environment: e.target.value as EnvironmentKind })}>
                    <option value="local">Local</option>
                    <option value="staging">Staging</option>
                    <option value="prod">Production</option>
                    <option value="custom">Custom</option>
                  </select>
                </label>
                <label className="er-field">
                  <span className="er-field-label">Host</span>
                  <input className="er-input" style={{ padding: '6px 8px', fontFamily: 'var(--font-mono)' }} value={editingConn.host} onChange={(e) => setEditingConn({ ...editingConn, host: e.target.value })} />
                </label>
                <label className="er-field">
                  <span className="er-field-label">Port</span>
                  <input className="er-input" type="number" style={{ padding: '6px 8px', fontFamily: 'var(--font-mono)' }} value={editingConn.port} onChange={(e) => setEditingConn({ ...editingConn, port: Number(e.target.value) })} />
                </label>
                <label className="er-field">
                  <span className="er-field-label">Username (ACL)</span>
                  <input className="er-input" style={{ padding: '6px 8px' }} value={editingConn.username ?? ''} onChange={(e) => setEditingConn({ ...editingConn, username: e.target.value || null })} />
                </label>
                <label className="er-field">
                  <span className="er-field-label">Password</span>
                  <input className="er-input" type="password" style={{ padding: '6px 8px' }} value={editingConn.password ?? ''} onChange={(e) => setEditingConn({ ...editingConn, password: e.target.value || null })} />
                </label>
                <label className="er-field">
                  <span className="er-field-label">Mode</span>
                  <select style={{ padding: '6px 8px' }} value={editingConn.mode} onChange={(e) => setEditingConn({ ...editingConn, mode: e.target.value as ConnectionConfig['mode'] })}>
                    <option value="standalone">Standalone</option>
                    <option value="cluster">Cluster</option>
                    <option value="sentinel">Sentinel</option>
                  </select>
                </label>
                <label className="er-field">
                  <span className="er-field-label">Key Separator</span>
                  <input className="er-input" style={{ padding: '6px 8px', fontFamily: 'var(--font-mono)' }} value={editingConn.separator} onChange={(e) => setEditingConn({ ...editingConn, separator: e.target.value || ':' })} />
                </label>
                <label className="er-field er-field--full" style={{ flexDirection: 'row', alignItems: 'center', gap: 10 }}>
                  <input type="checkbox" checked={editingConn.read_only} onChange={(e) => setEditingConn({ ...editingConn, read_only: e.target.checked })} />
                  <span>Enable Read-Only Safety Lock (blocks all writes, deletes & mutating CLI commands)</span>
                </label>
                <label className="er-field er-field--full" style={{ flexDirection: 'row', alignItems: 'center', gap: 10 }}>
                  <input
                    type="checkbox"
                    checked={editingConn.ssh?.enabled ?? false}
                    onChange={(e) => setEditingConn({ ...editingConn, ssh: { ...(editingConn.ssh ?? emptyConnection().ssh!), enabled: e.target.checked } })}
                  />
                  <span>Enable SSH Tunnel</span>
                </label>
                {editingConn.ssh?.enabled && (
                  <>
                    <label className="er-field">
                      <span className="er-field-label">SSH Host</span>
                      <input className="er-input" style={{ padding: '6px 8px' }} value={editingConn.ssh.host} onChange={(e) => setEditingConn({ ...editingConn, ssh: { ...editingConn.ssh!, host: e.target.value } })} />
                    </label>
                    <label className="er-field">
                      <span className="er-field-label">SSH Username</span>
                      <input className="er-input" style={{ padding: '6px 8px' }} value={editingConn.ssh.username} onChange={(e) => setEditingConn({ ...editingConn, ssh: { ...editingConn.ssh!, username: e.target.value } })} />
                    </label>
                  </>
                )}
              </div>
              {testResult && (
                <div className={`er-notice ${testResult.ok ? 'er-notice--ok' : 'er-notice--danger'}`} style={{ marginTop: 12 }}>
                  <span>{testResult.msg}</span>
                </div>
              )}
            </div>
            <div className="er-modal-foot">
              <button className="er-btn" onClick={handleTestConnection}>Test Connection</button>
              <div style={{ display: 'flex', gap: 8 }}>
                <button className="er-btn" onClick={() => setConnModalOpen(false)}>Cancel</button>
                <button className="er-btn er-btn--primary" onClick={handleSaveConnection}>Save Connection</button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* New Key Modal */}
      {newKeyModalOpen && (
        <div className="er-modal-backdrop" onClick={() => setNewKeyModalOpen(false)}>
          <div
            className="er-modal"
            role="dialog"
            aria-modal="true"
            aria-label={dict.newKey}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="er-modal-head">
              <span className="er-modal-title">{dict.newKey}</span>
              <X size={15} style={{ cursor: 'pointer' }} onClick={() => setNewKeyModalOpen(false)} />
            </div>
            <div className="er-modal-body" style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              <label className="er-field">
                <span className="er-field-label">Key Name</span>
                <input className="er-input" style={{ padding: '6px 8px', fontFamily: 'var(--font-mono)' }} value={newKeyName} onChange={(e) => setNewKeyName(e.target.value)} />
              </label>
              <label className="er-field">
                <span className="er-field-label">Type</span>
                <select style={{ padding: '6px 8px' }} value={newKeyType} onChange={(e) => setNewKeyType(e.target.value as RedisKeyType)}>
                  {KEY_TYPE_OPTIONS.map((t) => <option key={t} value={t}>{t.toUpperCase()}</option>)}
                </select>
              </label>
              <label className="er-field">
                <span className="er-field-label">TTL (seconds, optional)</span>
                <input className="er-input" type="number" style={{ padding: '6px 8px' }} value={newKeyTtl} onChange={(e) => setNewKeyTtl(e.target.value)} />
              </label>
              <label className="er-field">
                <span className="er-field-label">Initial Value</span>
                <textarea style={{ padding: 8, minHeight: 90, fontFamily: 'var(--font-mono)' }} value={newKeyValue} onChange={(e) => setNewKeyValue(e.target.value)} />
              </label>
            </div>
            <div className="er-modal-foot">
              <button className="er-btn" onClick={() => setNewKeyModalOpen(false)}>Cancel</button>
              <button className="er-btn er-btn--primary" onClick={handleCreateKey}>Create Key</button>
            </div>
          </div>
        </div>
      )}

      {/* Settings Modal */}
      {settingsOpen && (
        <div className="er-modal-backdrop" onClick={() => setSettingsOpen(false)}>
          <div
            className="er-modal er-modal--wide"
            role="dialog"
            aria-modal="true"
            aria-label={`${dict.settings} & Formatters`}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="er-modal-head">
              <span className="er-modal-title">{dict.settings} &amp; Formatters</span>
              <X size={15} style={{ cursor: 'pointer' }} onClick={() => setSettingsOpen(false)} />
            </div>
            <div className="er-modal-body">
              <div className="er-form-grid">
                <label className="er-field">
                  <span className="er-field-label">Language</span>
                  <select style={{ padding: '6px 8px' }} value={settings.language} onChange={(e) => setSettings({ ...settings, language: e.target.value })}>
                    <option value="en">English</option>
                    <option value="id">Bahasa Indonesia</option>
                    <option value="zh">中文</option>
                  </select>
                </label>
                <label className="er-field">
                  <span className="er-field-label">SCAN Count</span>
                  <input className="er-input" type="number" style={{ padding: '6px 8px' }} value={settings.scan_count} onChange={(e) => setSettings({ ...settings, scan_count: Number(e.target.value) })} />
                </label>
                <label className="er-field">
                  <span className="er-field-label">Key Separator</span>
                  <input className="er-input" style={{ padding: '6px 8px', fontFamily: 'var(--font-mono)' }} value={settings.key_separator} onChange={(e) => setSettings({ ...settings, key_separator: e.target.value || ':' })} />
                </label>
                <label className="er-field">
                  <span className="er-field-label">OverSize Limit (MB)</span>
                  <input className="er-input" type="number" style={{ padding: '6px 8px' }} value={settings.over_size_mb} onChange={(e) => setSettings({ ...settings, over_size_mb: Number(e.target.value) })} />
                </label>
              </div>
              <div style={{ marginTop: 16, fontSize: 12, color: 'var(--ink-muted)' }}>
                Custom Formatters: {formatters.length} · Protobuf Profiles: {profiles.length}
              </div>
            </div>
            <div className="er-modal-foot">
              <button className="er-btn" onClick={() => setSettingsOpen(false)}>Close</button>
              <button
                className="er-btn er-btn--primary"
                onClick={async () => {
                  const saved = await api.saveSettings(settings);
                  setSettings(saved);
                  setSettingsOpen(false);
                  showNotice('ok', 'Settings saved');
                }}
              >
                Save Settings
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Command Palette (⌘K) */}
      {paletteOpen && (
        <div className="er-modal-backdrop" onClick={() => setPaletteOpen(false)}>
          <div
            className="er-modal er-modal--palette"
            role="dialog"
            aria-modal="true"
            aria-label={dict.commandPalette}
            onClick={(e) => e.stopPropagation()}
          >
            <div style={{ padding: 10, borderBottom: '1px solid var(--border-graphite)' }}>
              <input
                autoFocus
                className="er-input"
                style={{ width: '100%', padding: '8px 10px', fontFamily: 'var(--font-mono)' }}
                placeholder="Jump to connection, key, or panel..."
                value={paletteQuery}
                onChange={(e) => setPaletteQuery(e.target.value)}
              />
            </div>
            <div style={{ maxHeight: 320, overflowY: 'auto', padding: 6 }}>
              {connections
                .filter((c) => !paletteQuery || c.name.toLowerCase().includes(paletteQuery.toLowerCase()))
                .map((c) => (
                  <div
                    key={c.id}
                    className="er-key-row"
                    onClick={() => {
                      setActiveConnId(c.id);
                      setActiveDb(c.db);
                      setPaletteOpen(false);
                      setPaletteQuery('');
                    }}
                  >
                    <Server size={12} style={{ color: '#FACC15', marginRight: 8 }} />
                    <span style={{ flex: 1 }}>{c.name}</span>
                    <span style={{ color: 'var(--ink-dim)', fontSize: 11 }}>{c.host}:{c.port}</span>
                  </div>
                ))}
              {keys
                .filter((k) => !paletteQuery || k.key.toLowerCase().includes(paletteQuery.toLowerCase()))
                .slice(0, 20)
                .map((k) => (
                  <div
                    key={k.key_b64}
                    className="er-key-row"
                    onClick={() => {
                      if (activeConnId) void loadKeyDetail(activeConnId, activeDb, k.key_b64);
                      setPaletteOpen(false);
                      setPaletteQuery('');
                    }}
                  >
                    <span style={{ color: KEY_TYPE_SPECTRAL[k.key_type].color, fontSize: 10, width: 32 }}>{KEY_TYPE_SPECTRAL[k.key_type].tag}</span>
                    <span className="er-key-name">{k.key}</span>
                  </div>
                ))}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
