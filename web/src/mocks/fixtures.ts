import type { User } from '@app/hooks/useUser';
import { discoverFixtures, state } from '@app/mocks/discover';
import { mockError, type MockRequest } from '@app/mocks/request';
import type {
  FallbackCandidate,
  FallbackHealth,
  FallbackJob,
  FallbackJobDetail,
  FallbackSettings,
  WantedTrack,
} from '@app/types/fallback';
import type { Album, AlbumSummary, Artist } from '@app/types/music';
import type { MusicRequest, RequestPage } from '@app/types/request';
import { MediaServerType } from '@server/constants/server';
import { UserType } from '@server/constants/user';
import { Permission } from '@server/lib/permissions';

export type { MockRequest };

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
  warnings: [],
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
  fallbackEnabled: true,
  lastfmEnabled: true,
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
  status: 4,
};

const download = {
  progress: 0.42,
  timeLeft: '00:04:12',
  state: 'downloading' as const,
  message: null,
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
  status: 5,
};

// Available, downloading, partially available, deleted, a download with a warning and one nobody asked for
const albumSummaries: AlbumSummary[] = [
  { ...albumSummary, lossy: { codec: 'opus', bitrateKbps: 128 } },
  {
    ...albumSummary,
    id: 'deezer:3',
    title: 'Second',
    albumType: 'ep',
    status: 3,
    download,
  },
  { ...albumSummary, id: 'deezer:5', title: 'Third', status: 4 },
  { ...albumSummary, id: 'deezer:6', title: 'Fourth', status: 7 },
  {
    ...albumSummary,
    id: 'deezer:7',
    title: 'Fifth',
    status: 3,
    download: {
      progress: 0.1,
      timeLeft: null,
      state: 'warning',
      message: 'No files found are eligible for import.',
    },
  },
  { ...albumSummary, id: 'deezer:8', title: 'Sixth', status: undefined },
  {
    ...albumSummary,
    id: 'deezer:9',
    title: 'Seventh',
    status: 3,
    lossy: null,
    download: { progress: 0, timeLeft: null, state: 'review', message: null },
  },
  {
    ...albumSummary,
    id: 'deezer:10',
    title: 'Eighth',
    status: 3,
    lossy: null,
    download: {
      progress: 0.6,
      timeLeft: null,
      state: 'tagging',
      message: null,
    },
  },
];

const albumOf = (summary: AlbumSummary): Album => ({
  ...summary,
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
});

const media = {
  download: null as typeof download | null,
  id: 1,
  musicId: artist.id,
  musicIds: [artist.id],
  title: artist.name,
  image: null,
  releaseDate: null,
  status: 2,
  needsMapping: true,
};

// Only what a request shows of its user
const requester = admin as unknown as User;

const request: MusicRequest = {
  id: 1,
  status: 1,
  monitor: 'all',
  artist: media,
  albums: [],
  requestedBy: requester,
  modifiedBy: null,
  fulfillmentState: 'none',
  fulfillmentError: null,
  options: {},
  createdAt: '2026-12-01T12:00:00.000Z',
  updatedAt: '2026-12-01T12:00:00.000Z',
};

const requestPage: RequestPage = {
  pageInfo: { pages: 1, pageSize: 10, results: 4, page: 1 },
  results: [
    request,
    {
      ...request,
      id: 3,
      status: 5,
      monitor: null,
      artist: { ...media, status: 5 },
      albums: [
        {
          ...media,
          id: 3,
          musicId: 'deezer:2',
          title: 'First Example',
          status: 5,
          lossy: { codec: 'opus', bitrateKbps: 128 },
          canFallback: false,
        },
      ],
      fulfillmentState: 'sent',
    },
    {
      ...request,
      id: 2,
      status: 2,
      monitor: null,
      albums: [
        {
          ...media,
          id: 2,
          musicId: 'deezer:3',
          title: 'Second',
          status: 3,
          download,
          canFallback: false,
          fallbackJob: { id: 3, state: 'downloading', error: null },
        },
      ],
      modifiedBy: requester,
      fulfillmentState: 'sent',
    },
    {
      ...request,
      id: 4,
      status: 2,
      monitor: null,
      artist: { ...media, status: 5 },
      albums: [
        {
          ...media,
          id: 4,
          musicId: 'deezer:5',
          title: 'Third',
          status: 3,
          canFallback: true,
        },
        {
          ...media,
          id: 5,
          musicId: 'deezer:7',
          title: 'A Much Longer Album Title That Has to Wrap on a Phone',
          status: 3,
          canFallback: true,
          fallbackJob: {
            id: 7,
            state: 'failed',
            error: 'No match was good enough to download.',
          },
        },
        {
          ...media,
          id: 6,
          musicId: 'deezer:9',
          title: 'Seventh',
          status: 3,
          canFallback: false,
          fallbackJob: { id: 1, state: 'review', error: null },
        },
      ],
      fulfillmentState: 'sent',
    },
  ],
};

// Fallback

const fallbackSettings: FallbackSettings = {
  enabled: true,
  triggers: {
    unmapped: { enabled: true, hours: 72 },
    unreachable: { enabled: false, hours: 24 },
    notGrabbed: { enabled: true, days: 14 },
  },
  lidarrStagingPath: '/downloads/cratearr',
  rateLimitKbps: null,
};

const healthy: FallbackHealth = {
  available: true,
  reason: null,
  programs: [
    { name: 'yt-dlp', version: '2026.11.04', error: null },
    { name: 'deno', version: '2.1.4', error: null },
    { name: 'ffmpeg', version: '7.1', error: null },
  ],
  stagingDir: { path: '/staging', error: null },
  libraryDir: { path: null, error: null },
  cookies: true,
  lastSuccessAt: '2026-12-20T18:30:00.000Z',
  lastError: null,
  pausedUntil: null,
  ytDlpOutdated: false,
};

const withoutDeno: FallbackHealth = {
  ...healthy,
  available: false,
  reason: 'deno is missing. yt-dlp needs it to read YouTube.',
  programs: [
    healthy.programs[0],
    { name: 'deno', version: null, error: 'Not found in PATH' },
    healthy.programs[2],
  ],
  stagingDir: { path: null, error: null },
  cookies: false,
  lastSuccessAt: null,
  lastError: 'YouTube asked for a sign-in (HTTP 403).',
  pausedUntil: '2026-12-21T12:30:00.000Z',
  ytDlpOutdated: true,
};

const wanted: WantedTrack[] = [
  ['Opening', 185],
  ['Second Wind', 240],
  ['Interlude', 62],
  ['The Long Way Round, Part One', 412],
  ['Closing Time', 305],
].map(([title, durationS], index) => ({
  disc: 1,
  position: index + 1,
  title: title as string,
  durationS: durationS as number,
}));

const source = (
  index: number,
  title: string,
  durationS: number | null,
  score: number
) => ({
  url: `https://music.youtube.com/watch?v=track${index}`,
  title,
  durationS,
  channel: 'The Examples - Topic',
  score,
  byPosition: false,
});

const candidates: FallbackCandidate[] = [
  {
    title: 'First Example',
    artist: 'The Examples',
    url: 'https://music.youtube.com/playlist?list=OLAK5uy_one',
    byTrack: false,
    score: 0.78,
    tracks: [
      source(1, 'Opening', 185, 0.98),
      source(2, 'Second Wind', 241, 0.96),
      null,
      source(4, 'The Long Way Round (Part 1) [Live]', 468, 0.52),
      source(5, 'Closing Time', 305, 0.97),
    ],
    notes: [
      'Track 3 is missing from this playlist.',
      'Track 4 looks like a live version.',
    ],
    fromLink: false,
  },
  {
    title: 'First Example (Deluxe)',
    artist: 'The Examples',
    url: 'https://music.youtube.com/playlist?list=OLAK5uy_two',
    byTrack: false,
    score: 0.71,
    tracks: wanted.map((track, index) =>
      source(index + 1, track.title, (track.durationS ?? 0) + 1, 0.9)
    ),
    notes: ['The title says Deluxe.'],
    fromLink: false,
  },
  {
    title: 'Single tracks',
    artist: 'The Examples',
    url: 'https://music.youtube.com/search?q=The+Examples+First+Example',
    byTrack: true,
    score: 0.64,
    tracks: wanted.map((track, index) =>
      source(index + 1, track.title, track.durationS, 0.75)
    ),
    notes: [],
    fromLink: false,
  },
];

const jobBase: FallbackJob = {
  id: 1,
  state: 'review',
  trigger: 'manual',
  requestId: 4,
  artist: { musicId: 'deezer:1', title: 'The Examples' },
  album: {
    musicId: 'deezer:9',
    title: 'Seventh',
    image: null,
    releaseDate: '2020-02-20',
  },
  placement: null,
  score: 0.78,
  progress: 0,
  tracksTotal: 5,
  tracksDone: 0,
  error: null,
  candidateCount: 3,
  codec: null,
  bitrateKbps: null,
  createdAt: '2026-12-21T09:00:00.000Z',
  updatedAt: '2026-12-21T09:05:00.000Z',
};

const jobs: FallbackJob[] = [
  jobBase,
  {
    ...jobBase,
    id: 2,
    state: 'matching',
    trigger: 'unmapped',
    album: { ...jobBase.album, title: 'Matching Example' },
    score: null,
    candidateCount: 0,
  },
  {
    ...jobBase,
    id: 3,
    state: 'downloading',
    trigger: 'unreachable',
    album: { ...jobBase.album, title: 'Second' },
    score: 0.91,
    progress: 0.42,
    tracksDone: 2,
  },
  {
    ...jobBase,
    id: 4,
    state: 'queued',
    trigger: 'notGrabbed',
    album: { ...jobBase.album, title: 'Queued Example' },
    score: 0.88,
  },
  {
    ...jobBase,
    id: 5,
    state: 'done',
    album: { ...jobBase.album, title: 'First Example' },
    score: 0.93,
    progress: 1,
    tracksDone: 5,
    placement: 'lidarr',
    codec: 'opus',
    bitrateKbps: 128,
  },
  {
    ...jobBase,
    id: 6,
    state: 'cancelled',
    album: { ...jobBase.album, title: 'Cancelled Example' },
    candidateCount: 0,
  },
  {
    ...jobBase,
    id: 7,
    state: 'failed',
    album: {
      ...jobBase.album,
      title: 'A Much Longer Album Title That Has to Wrap on a Phone',
    },
    score: 0.41,
    error: 'No match was good enough to download.',
  },
];

// What a link gave: its tracks in another order, two paired by their place only.
const linkCandidate: FallbackCandidate = {
  title: 'First Example',
  artist: 'The Examples',
  url: 'https://music.youtube.com/playlist?list=OLAK5uy_link',
  byTrack: false,
  score: 0.52,
  tracks: wanted.map((track, index) => ({
    ...source(index + 1, track.title, track.durationS, 0.95),
    ...(index >= 3
      ? {
          title: `トラック ${index + 1}`,
          score: 0.2,
          byPosition: true,
        }
      : {}),
  })),
  notes: ['track 4 was paired by position: "トラック 4"'],
  fromLink: true,
};

/** When a link was sent to a job, in the order of the requests. */
const linked = new Map<string, number>();

const detailOf = (job: FallbackJob): FallbackJobDetail => {
  const polls = linked.get(String(job.id));
  const keepsMatches = job.state === 'review' || job.state === 'failed';
  const matches = keepsMatches ? candidates : [];
  if (polls === undefined) {
    return { ...job, wanted, candidates: matches, link: null };
  }
  // The link is read on the third look
  linked.set(String(job.id), polls + 1);
  if (polls < 2) {
    return {
      ...job,
      state: 'matching',
      wanted,
      candidates: matches,
      link: null,
    };
  }
  return {
    ...job,
    state: 'review',
    error: null,
    wanted,
    candidates: [linkCandidate, ...matches],
    candidateCount: matches.length + 1,
    link: 'https://music.youtube.com/playlist?list=OLAK5uy_link',
  };
};

const jobDetails = Object.fromEntries(
  jobs.map((job): [string, () => FallbackJobDetail] => [
    `/api/v1/fallback/${job.id}`,
    () => detailOf(job),
  ])
);

const sendLink = ({ params, body }: MockRequest) => {
  const url = String((body as { url?: string } | undefined)?.url ?? '');
  if (!/^https:\/\/(music\.)?youtube\.com\/(playlist|browse|watch)/.test(url))
    return mockError(400);
  linked.set(params.id, 0);
  return detailOf(jobs.find((job) => String(job.id) === params.id) ?? jobBase);
};

let healthChecks = 0;

const searchResults = {
  source: 'deezer',
  page: 1,
  totalPages: 1,
  totalResults: 7,
  results: [
    { ...artist, mediaType: 'artist' },
    ...albumSummaries.map((summary) => ({
      ...summary,
      mediaType: 'album',
    })),
  ],
};

const quota = { used: 0, restricted: false };

export const fixtures: Record<string, unknown> = {
  '/api/v1/status': {
    version: '0.6.0',
    commitTag: 'local',
    updateAvailable: false,
    commitsBehind: 0,
    restartRequired: false,
  },
  '/api/v1/status/appdata': { appData: true, appDataPath: '/data' },
  '/api/v1/settings/public': () => ({
    ...publicSettings,
    discoverRegion: state.mainRegion,
  }),
  '/api/v1/auth/me': admin,
  '/api/v1/backdrops': [],
  ...discoverFixtures,
  '/api/v1/request': requestPage,
  '/api/v1/settings/fallback': fallbackSettings,
  'post /api/v1/settings/fallback': fallbackSettings,
  '/api/v1/settings/fallback/health': healthy,
  // The second check finds deno missing, the third finds it again
  'post /api/v1/settings/fallback/health': () =>
    healthChecks++ % 2 === 0 ? withoutDeno : healthy,
  '/api/v1/fallback': {
    pageInfo: { pages: 1, pageSize: 10, results: jobs.length, page: 1 },
    results: jobs,
  },
  '/api/v1/fallback/count': { review: 1, active: 3, failed: 1 },
  ...jobDetails,
  'post /api/v1/fallback/:id/link': sendLink,
  'post /api/v1/request/4/fallback': {},
  '/api/v1/request/2/candidates/1': [{ ...artist, linked: true }],
  '/api/v1/service/lidarr': [],
  '/api/v1/settings/notifications/ntfy': {
    ntfyUrl: '',
    ntfyTokenSet: false,
    locked: [],
  },
  '/api/v1/request/count': {
    total: 2,
    pending: 1,
    approved: 1,
    declined: 0,
    failed: 0,
    completed: 0,
    mapping: 1,
  },
  '/api/v1/issue': emptyPage,
  '/api/v1/issue/count': { total: 0, open: 0, closed: 0 },
  '/api/v1/media': emptyPage,
  '/api/v1/search': ({ url }: MockRequest) =>
    url.searchParams.get('query') === 'zzzz'
      ? {
          source: 'deezer',
          page: 1,
          totalPages: 1,
          totalResults: 0,
          results: [],
        }
      : searchResults,
  '/api/v1/artist/deezer:1': artist,
  '/api/v1/artist/deezer:1/albums': albumSummaries,
  '/api/v1/artist/deezer:1/related': [
    { ...artist, id: 'deezer:4', name: 'The Samples' },
  ],
  ...Object.fromEntries(
    albumSummaries.map((summary) => [
      `/api/v1/album/${summary.id}`,
      albumOf(summary),
    ])
  ),
  '/api/v1/blocklist': emptyPage,
  '/api/v1/user': {
    pageInfo: { pages: 1, pageSize: 10, results: 1, page: 1 },
    results: [admin],
  },
  '/api/v1/user/1': admin,
  '/api/v1/user/1/quota': { movie: quota, tv: quota },
  '/api/v1/user/1/requests': requestPage,
  '/api/v1/user/1/watch_data': { recentlyWatched: [], playCount: 0 },
  '/api/v1/settings/main': () => ({
    ...publicSettings,
    discoverRegion: state.mainRegion,
    apiKey: 'mock-api-key',
    defaultPermissions: Permission.REQUEST,
    defaultQuotas: { movie: {}, tv: {} },
    locked: [],
  }),
  'post /api/v1/settings/main': ({ body }: MockRequest) => {
    state.mainRegion =
      (body as { discoverRegion?: string }).discoverRegion ?? '';
    return {};
  },
  '/api/v1/settings/about': {
    version: '0.6.0',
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
  '/api/v1/settings/metadata': { lastfmApiKeySet: true, locked: [] },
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
  '/api/v1/user/1/settings/main': () => ({
    username: 'admin',
    email: 'admin@example.com',
    locale: '',
    discoverRegion: state.userRegion,
  }),
  'post /api/v1/user/1/settings/main': ({ body }: MockRequest) => {
    state.userRegion =
      (body as { discoverRegion?: string }).discoverRegion ?? '';
    return {};
  },
  '/api/v1/user/1/settings/password': { hasPassword: true },
  '/api/v1/user/1/settings/permissions': { permissions: Permission.ADMIN },
  '/api/v1/settings/jobs': [
    ['lidarr-scan', 'Lidarr library scan', 'fixed', '0 0 3 * * *'],
    ['lidarr-recent-sync', 'Lidarr recent changes', 'minutes', '0 */5 * * * *'],
    ['download-sync', 'Download sync', 'minutes', '0 * * * * *'],
    ['availability-sync', 'Availability sync', 'fixed', '0 0 4 * * *'],
    ['cache-clean-up', 'Cache clean-up', 'fixed', '0 0 5 * * *'],
  ].map(([id, name, interval, schedule], index) => ({
    id,
    name,
    interval,
    schedule,
    nextExecutionTime: new Date(
      Date.now() + 300000 * (index + 1)
    ).toISOString(),
    lastExecutionTime: index === 4 ? null : '2026-12-21T03:00:00.000Z',
    lastError: index === 1 ? 'Lidarr did not answer within 10 seconds.' : null,
    running: index === 2,
  })),
  'post /api/v1/settings/jobs/lidarr-scan/run': {},
  '/api/v1/settings/cache': {
    providers: [
      { id: 'deezer', name: 'Deezer', entries: 1204, bytes: 8421376 },
      { id: 'lastfm', name: 'Last.fm', entries: 310, bytes: 1048576 },
    ],
    images: { files: 530, bytes: 73400320 },
  },
  'post /api/v1/settings/cache/deezer/flush': {},
  '/api/v1/settings/lidarr/webhook': {
    path: '/api/v1/webhook/lidarr?token=mock-token-0123456789abcdef',
    lastReceivedAt: new Date(Date.now() - 120000).toISOString(),
  },
  '/api/v1/languages': [],
};
