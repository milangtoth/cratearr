import type { Album, AlbumSummary, Artist } from '@app/types/music';
import { DiscoverSliderType } from '@server/constants/discover';
import { MediaServerType } from '@server/constants/server';
import { UserType } from '@server/constants/user';
import { Permission } from '@server/lib/permissions';

const now = '2026-01-01T00:00:00.000Z';

const emptyPage = {
  pageInfo: { pages: 1, pageSize: 20, results: 0, page: 1 },
  results: [],
};

const admin = {
  id: 1,
  email: 'admin@example.com',
  username: 'admin',
  displayName: 'admin',
  avatar: '/os_icon.svg',
  permissions: Permission.ADMIN,
  userType: UserType.LOCAL,
  requestCount: 0,
  createdAt: now,
  updatedAt: now,
  settings: { locale: 'en' },
};

const publicSettings = {
  initialized: true,
  ownerCreated: true,
  oidcLogin: true,
  oidcName: 'Authentik',
  applicationTitle: 'Cratearr',
  applicationUrl: '',
  hideAvailable: false,
  hideBlocklisted: false,
  hideRequested: false,
  localLogin: true,
  mediaServerLogin: true,
  movie4kEnabled: false,
  series4kEnabled: false,
  discoverRegion: '',
  streamingRegion: '',
  originalLanguage: '',
  mediaServerType: MediaServerType.JELLYFIN,
  partialRequestsEnabled: true,
  enableSpecialEpisodes: false,
  cacheImages: false,
  vapidPublic: '',
  enablePushRegistration: false,
  locale: 'en',
  emailEnabled: false,
  newPlexLogin: false,
  youtubeUrl: '',
  versionCheck: false,
  plexClientIdentifier: '',
};

const artist: Artist = {
  id: 'deezer:1',
  name: 'The Examples',
  image: null,
  disambiguation: '',
  source: 'deezer',
  backdrop: null,
  overview: 'A band that only exists in the fixtures.',
  overviewSource: 'lastfm',
  genres: ['Rock', 'Electronic'],
  deezerId: 1,
};

const albumSummary: AlbumSummary = {
  id: 'deezer:2',
  title: 'First Example',
  artist: { id: artist.id, name: artist.name },
  image: null,
  disambiguation: '',
  releaseDate: '2020-02-20',
  albumType: 'album',
  secondaryTypes: [],
};

const album: Album = {
  ...albumSummary,
  source: 'deezer',
  overview: '',
  genres: ['Rock'],
  label: 'Example Records',
  trackCount: 2,
  duration: 425,
  tracks: [
    { title: 'One', artist: artist.name, disc: 1, position: 1, duration: 185 },
    { title: 'Two', artist: 'A Guest', disc: 1, position: 2, duration: 240 },
  ],
  tracksSource: null,
};

const quota = { used: 0, restricted: false };

export const fixtures: Record<string, unknown> = {
  '/api/v1/status': {
    version: '0.1.0',
    commitTag: 'local',
    updateAvailable: false,
    commitsBehind: 0,
    restartRequired: false,
  },
  '/api/v1/status/appdata': { appData: true, appDataPath: '/data' },
  '/api/v1/settings/public': publicSettings,
  '/api/v1/auth/me': admin,
  '/api/v1/backdrops': [],
  '/api/v1/settings/discover': [
    DiscoverSliderType.RECENTLY_ADDED,
    DiscoverSliderType.RECENT_REQUESTS,
  ].map((type, order) => ({
    id: order + 1,
    type,
    order,
    enabled: true,
    isBuiltIn: true,
  })),
  '/api/v1/request': emptyPage,
  '/api/v1/request/count': {
    total: 0,
    movie: 0,
    tv: 0,
    pending: 0,
    approved: 0,
    declined: 0,
    processing: 0,
    available: 0,
    completed: 0,
  },
  '/api/v1/issue': emptyPage,
  '/api/v1/issue/count': { total: 0, open: 0, closed: 0 },
  '/api/v1/media': emptyPage,
  '/api/v1/search': {
    source: 'deezer',
    page: 1,
    totalPages: 1,
    totalResults: 2,
    results: [
      { ...artist, mediaType: 'artist' },
      { ...albumSummary, mediaType: 'album' },
    ],
  },
  '/api/v1/artist/deezer:1': artist,
  '/api/v1/artist/deezer:1/albums': [
    albumSummary,
    { ...albumSummary, id: 'deezer:3', title: 'Second', albumType: 'ep' },
  ],
  '/api/v1/artist/deezer:1/related': [
    { ...artist, id: 'deezer:4', name: 'The Samples' },
  ],
  '/api/v1/album/deezer:2': album,
  '/api/v1/blocklist': emptyPage,
  '/api/v1/user': {
    pageInfo: { pages: 1, pageSize: 10, results: 1, page: 1 },
    results: [admin],
  },
  '/api/v1/user/1': admin,
  '/api/v1/user/1/quota': { movie: quota, tv: quota },
  '/api/v1/user/1/requests': emptyPage,
  '/api/v1/user/1/watch_data': { recentlyWatched: [], playCount: 0 },
  '/api/v1/settings/main': {
    ...publicSettings,
    apiKey: 'mock-api-key',
    defaultPermissions: Permission.REQUEST,
    defaultQuotas: { movie: {}, tv: {} },
    locked: [],
  },
  '/api/v1/settings/about': {
    version: '0.1.0',
    totalMediaItems: 0,
    totalRequests: 0,
    tz: 'Etc/UTC',
    appDataPath: '/data',
  },
  '/api/v1/settings/login': {
    jellyfinUrl: 'http://jellyfin:8096',
    oidcIssuerUrl: 'https://auth.example.com/application/o/cratearr/',
    oidcClientId: 'cratearr',
    oidcClientSecretSet: true,
    oidcName: 'Authentik',
    locked: ['jellyfinUrl'],
  },
  'post /api/v1/settings/login/test': { jellyfin: 'Home (10.11.0)' },
  '/api/v1/settings/metadata': { lastfmApiKeySet: false, locked: [] },
  '/api/v1/settings/lidarr': [
    {
      id: 1,
      name: 'Lidarr',
      hostname: 'lidarr',
      port: 8686,
      useSsl: false,
      baseUrl: '',
      apiKeySet: true,
      externalUrl: '',
      activeProfileId: 1,
      activeProfileName: 'Lossless',
      activeMetadataProfileId: 1,
      activeMetadataProfileName: 'Standard',
      activeDirectory: '/music',
      tags: [],
      isDefault: true,
      isSecondary: false,
      syncEnabled: true,
      preventSearch: false,
      tagRequests: false,
      locked: false,
    },
  ],
  'post /api/v1/settings/lidarr/test': {
    version: '3.1.6',
    profiles: [{ id: 1, name: 'Lossless' }],
    metadataProfiles: [{ id: 1, name: 'Standard' }],
    rootFolders: [{ id: 1, path: '/music' }],
    tags: [{ id: 1, label: 'requests' }],
  },
  '/api/v1/user/1/settings/main': {
    username: 'admin',
    email: 'admin@example.com',
    locale: '',
    discoverRegion: '',
  },
  '/api/v1/user/1/settings/password': { hasPassword: true },
  '/api/v1/user/1/settings/permissions': { permissions: Permission.ADMIN },
  '/api/v1/settings/jobs': [],
  '/api/v1/settings/cache': {
    apiCaches: [],
    imageCache: {},
    dnsCache: { entries: {}, stats: {} },
  },
  '/api/v1/regions': [],
  '/api/v1/languages': [],
};
