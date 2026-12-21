import { mockError, type MockRequest } from '@app/mocks/request';
import type {
  DiscoverGenre,
  DiscoverRegion,
  DiscoverSlider,
} from '@app/types/discover';
import { SliderType } from '@app/types/discover';
import type { AlbumSummary, ArtistSummary } from '@app/types/music';

/** The Discover part of the fixtures: charts that change with the region, and sliders that can be edited. */

export const state = { mainRegion: '', userRegion: '' };

const regions: DiscoverRegion[] = [
  { code: 'DE', name: 'Germany' },
  { code: 'NL', name: 'Netherlands' },
  { code: 'US', name: 'United States' },
];

const genres: DiscoverGenre[] = [
  'Pop',
  'Rap/Hip Hop',
  'Rock',
  'Dance',
  'R&B',
  'Alternative',
  'Electro',
  'Folk',
  'Reggae',
  'Jazz',
  'Classical',
  'Metal',
].map((name, i) => ({ id: 100 + i, name, image: cover(name, 640, 3) }));

function cover(seed: string, size = 300, hueSteps = 7): string {
  const hue = ([...seed].reduce((a, c) => a + c.charCodeAt(0), 0) * 37) % 360;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue},60%,40%)"/><stop offset="1" stop-color="hsl(${(hue + hueSteps * 20) % 360},55%,22%)"/></linearGradient></defs><rect width="100%" height="100%" fill="url(#g)"/></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

export const effectiveRegion = (url: URL): string => {
  const region = url.searchParams.get('region');
  if (region) return region.toUpperCase();
  const own = state.userRegion;
  if (own && own !== 'all') return own;
  return own === 'all' ? '' : state.mainRegion;
};

const regionName = (url: URL) =>
  regions.find((r) => r.code === effectiveRegion(url))?.name ?? 'Worldwide';

const status = (i: number) =>
  [undefined, 4, undefined, 5, 3, undefined, 2][
    i % 7
  ] as AlbumSummary['status'];

const artistAt = (i: number, label: string): ArtistSummary => ({
  id: `deezer:${1000 + i}`,
  name: `${label} Artist ${i + 1}`,
  image: cover(`artist ${label} ${i}`),
  disambiguation: '',
  status: status(i + 2),
});

const albumAt = (i: number, label: string): AlbumSummary => ({
  id: `deezer:${2000 + i}`,
  title: `${label} Album ${i + 1}`,
  artist: { id: `deezer:${1000 + i}`, name: `${label} Artist ${i + 1}` },
  image: cover(`album ${label} ${i}`),
  disambiguation: '',
  releaseDate: `2026-${String(12 - (i % 3)).padStart(2, '0')}-${String(20 - (i % 15)).padStart(2, '0')}`,
  albumType: 'album',
  secondaryTypes: [],
  status: status(i),
  ...(i % 7 === 4
    ? {
        download: {
          progress: 0.4,
          timeLeft: '00:03:00',
          state: 'downloading' as const,
        } as AlbumSummary['download'],
      }
    : {}),
});

/** 20 to a page, like the server */
const paged = <T>(total: number, at: (i: number) => T, extra?: object) => {
  return ({ url }: MockRequest) => {
    const page = Number(url.searchParams.get('page') ?? 1);
    const results = Array.from({ length: total }, (_, i) => at(i)).slice(
      (page - 1) * 20,
      page * 20
    );
    return {
      page,
      totalPages: Math.ceil(total / 20),
      totalResults: total,
      results,
      ...extra,
    };
  };
};

const genreLabel = (url: URL) =>
  genres.find((g) => String(g.id) === url.searchParams.get('genre'))?.name;

const chart =
  <T>(total: number, make: (i: number, label: string) => T, extra?: object) =>
  (req: MockRequest) => {
    const label = genreLabel(req.url) ?? regionName(req.url);
    return paged(total, (i) => make(i, label), extra)(req);
  };

const defaultSliders: DiscoverSlider[] = [
  [SliderType.RECENTLY_ADDED],
  [SliderType.RECENT_REQUESTS],
  [SliderType.POPULAR_ALBUMS],
  [SliderType.NEW_RELEASES],
  [SliderType.POPULAR_ARTISTS],
  [SliderType.SIMILAR_ARTISTS],
  [SliderType.GENRES],
  [SliderType.LASTFM_ARTISTS],
  [SliderType.LASTFM_TAGS],
].map(([type], order) => ({
  id: order + 1,
  type,
  title: null,
  data: null,
  enabled: true,
  isBuiltIn: true,
  order,
}));

const customSliders: DiscoverSlider[] = [
  {
    id: 20,
    type: SliderType.GENRE_ALBUMS,
    title: 'Rock albums',
    data: '102',
    enabled: true,
    isBuiltIn: false,
    order: 9,
  },
  {
    id: 21,
    type: SliderType.SEARCH,
    title: 'Nothing found',
    data: 'zzzz',
    enabled: true,
    isBuiltIn: false,
    order: 10,
  },
  {
    id: 22,
    type: SliderType.LASTFM_TAG,
    title: 'Broken tag',
    data: 'broken',
    enabled: false,
    isBuiltIn: false,
    order: 11,
  },
];

let sliders: DiscoverSlider[] = [...defaultSliders, ...customSliders];
let nextId = 30;

const ordered = () => sliders.map((s, order) => ({ ...s, order }));

export const discoverFixtures: Record<string, unknown> = {
  '/api/v1/discover/regions': regions,
  '/api/v1/discover/genres': genres,
  '/api/v1/discover/lastfm/tags': [
    'indie',
    'electronic',
    'seen live',
    'female vocalists',
    'chillout',
    'post-rock',
    'ambient',
    'shoegaze',
  ].map((name) => ({ name })),
  '/api/v1/discover/albums/popular': chart(100, albumAt),
  '/api/v1/discover/albums/new': chart(45, albumAt),
  '/api/v1/discover/albums/recent': () => ({
    page: 1,
    totalPages: 1,
    totalResults: 12,
    results: Array.from({ length: 12 }, (_, i) => albumAt(i + 50, 'Recent')),
  }),
  '/api/v1/discover/artists/popular': chart(80, artistAt),
  '/api/v1/discover/artists/similar': paged(30, (i) => artistAt(i, 'Similar'), {
    basedOn: { id: 'deezer:1', name: 'The Examples' },
  }),
  '/api/v1/discover/lastfm/artists': paged(40, (i) => artistAt(i, 'Last.fm')),
  '/api/v1/discover/tag/broken/artists': () => mockError(502),
  '/api/v1/discover/tag/:tag/artists': (req: MockRequest) =>
    paged(30, (i) => artistAt(i, req.params.tag))(req),
  '/api/v1/settings/discover': () => ordered(),
  'post /api/v1/settings/discover': ({ body }: MockRequest) => {
    const list = body as DiscoverSlider[];
    sliders = list.map((item) => ({
      ...(sliders.find((s) => s.id === item.id) as DiscoverSlider),
      enabled: item.enabled,
    }));
    return ordered();
  },
  'post /api/v1/settings/discover/add': ({ body }: MockRequest) => {
    const { type, title, data } = body as Pick<
      DiscoverSlider,
      'type' | 'title' | 'data'
    >;
    const slider = {
      id: nextId++,
      type,
      title,
      data,
      enabled: true,
      isBuiltIn: false,
      order: sliders.length,
    };
    sliders = [...sliders, slider];
    return slider;
  },
  'put /api/v1/settings/discover/:id': ({ body, params }: MockRequest) => {
    const { title, data } = body as Pick<DiscoverSlider, 'title' | 'data'>;
    sliders = sliders.map((s) =>
      String(s.id) === params.id ? { ...s, title, data } : s
    );
    return sliders.find((s) => String(s.id) === params.id);
  },
  'delete /api/v1/settings/discover/:id': ({ params }: MockRequest) => {
    sliders = sliders.filter((s) => String(s.id) !== params.id);
    return {};
  },
  'post /api/v1/settings/discover/reset': () => {
    sliders = [...defaultSliders];
    return ordered();
  },
};
