export type LanguageCode = 'en' | 'id' | 'zh';

export interface I18nDict {
  connections: string;
  newConnection: string;
  newGroup: string;
  filterConnections: string;
  scanPlaceholder: string;
  scanNext: string;
  loadAll: string;
  cancel: string;
  treeView: string;
  flatView: string;
  newKey: string;
  batchSelect: string;
  batchDelete: string;
  exportKeys: string;
  importBatch: string;
  readOnlyLocked: string;
  refresh: string;
  saveChanges: string;
  deleteKey: string;
  renameKey: string;
  setTtl: string;
  settings: string;
  commandPalette: string;
  serverStatus: string;
  slowLog: string;
  memoryAnalysis: string;
  hotKeys: string;
  cli: string;
  commandLog: string;
  monitor: string;
  pubSub: string;
  decoder: string;
  noConnectionSelected: string;
  noKeySelected: string;
}

const DICTIONARIES: Record<LanguageCode, I18nDict> = {
  en: {
    connections: 'Connections',
    newConnection: 'New Connection',
    newGroup: 'Group',
    filterConnections: 'Filter connections...',
    scanPlaceholder: 'SCAN pattern (e.g. session:*)',
    scanNext: 'SCAN Next',
    loadAll: 'Load All',
    cancel: 'Cancel',
    treeView: 'Tree',
    flatView: 'Flat',
    newKey: 'New Key',
    batchSelect: 'Select',
    batchDelete: 'Delete Selected',
    exportKeys: 'Export',
    importBatch: 'Import',
    readOnlyLocked: 'Read-Only Mode Active — Writes Disabled',
    refresh: 'Refresh',
    saveChanges: 'Save',
    deleteKey: 'Delete',
    renameKey: 'Rename',
    setTtl: 'TTL',
    settings: 'Settings',
    commandPalette: 'Command Palette',
    serverStatus: 'Server Status',
    slowLog: 'SlowLog',
    memoryAnalysis: 'Memory Analysis',
    hotKeys: 'HotKeys',
    cli: 'Interactive CLI',
    commandLog: 'Command Log',
    monitor: 'Monitor',
    pubSub: 'Pub/Sub',
    decoder: 'Decoder',
    noConnectionSelected: 'Select or connect to a Redis server on the calibrated rail.',
    noKeySelected: 'Select a key from the explorer to inspect or decode its payload.',
  },
  id: {
    connections: 'Koneksi',
    newConnection: 'Koneksi Baru',
    newGroup: 'Grup',
    filterConnections: 'Filter koneksi...',
    scanPlaceholder: 'Pola SCAN (mis. session:*)',
    scanNext: 'SCAN Lanjut',
    loadAll: 'Muat Semua',
    cancel: 'Batal',
    treeView: 'Pohon',
    flatView: 'Datar',
    newKey: 'Kunci Baru',
    batchSelect: 'Pilih',
    batchDelete: 'Hapus Terpilih',
    exportKeys: 'Ekspor',
    importBatch: 'Impor',
    readOnlyLocked: 'Mode Baca-Saja Aktif — Penulisan Dinonaktifkan',
    refresh: 'Segarkan',
    saveChanges: 'Simpan',
    deleteKey: 'Hapus',
    renameKey: 'Ubah Nama',
    setTtl: 'TTL',
    settings: 'Pengaturan',
    commandPalette: 'Palet Perintah',
    serverStatus: 'Status Server',
    slowLog: 'SlowLog',
    memoryAnalysis: 'Analisis Memori',
    hotKeys: 'HotKeys',
    cli: 'CLI Interaktif',
    commandLog: 'Log Perintah',
    monitor: 'Monitor',
    pubSub: 'Pub/Sub',
    decoder: 'Dekoder',
    noConnectionSelected: 'Pilih atau sambungkan ke server Redis pada rel kalibrasi.',
    noKeySelected: 'Pilih kunci dari penjelajah untuk memeriksa atau mendekode muatannya.',
  },
  zh: {
    connections: '连接管理',
    newConnection: '新建连接',
    newGroup: '分组',
    filterConnections: '筛选连接...',
    scanPlaceholder: 'SCAN 匹配模式 (例如 session:*)',
    scanNext: '继续 SCAN',
    loadAll: '加载全部',
    cancel: '取消',
    treeView: '树形',
    flatView: '列表',
    newKey: '新建键',
    batchSelect: '多选',
    batchDelete: '批量删除',
    exportKeys: '导出',
    importBatch: '导入',
    readOnlyLocked: '只读模式已锁定 — 禁止写入操作',
    refresh: '刷新',
    saveChanges: '保存',
    deleteKey: '删除',
    renameKey: '重命名',
    setTtl: '过期时间',
    settings: '设置',
    commandPalette: '命令面板',
    serverStatus: '服务状态',
    slowLog: '慢日志',
    memoryAnalysis: '内存分析',
    hotKeys: '热点键',
    cli: '交互命令行',
    commandLog: '执行日志',
    monitor: '实时监控',
    pubSub: '发布订阅',
    decoder: '解码管道',
    noConnectionSelected: '请在左侧连接栏选择或连接到 Redis 实例。',
    noKeySelected: '请在键浏览器中选择一个键以查看或解码数据。',
  },
};

export function getDict(lang: string | undefined): I18nDict {
  if (lang === 'id') return DICTIONARIES.id;
  if (lang === 'zh') return DICTIONARIES.zh;
  return DICTIONARIES.en;
}
