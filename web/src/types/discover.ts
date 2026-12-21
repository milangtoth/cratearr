import type { BaseSearchResult } from '@app/hooks/useDiscover';
import type {
  AlbumSummary,
  ArtistSummary,
  SearchResult,
} from '@app/types/music';

/** Answers of /discover and /settings/discover. Mirrors the contract in docs/05. */

export const SliderType = {
  RECENTLY_ADDED: 1,
  RECENT_REQUESTS: 2,
  POPULAR_ALBUMS: 101,
  POPULAR_ARTISTS: 102,
  NEW_RELEASES: 103,
  GENRES: 104,
  LASTFM_ARTISTS: 105,
  LASTFM_TAGS: 106,
  SIMILAR_ARTISTS: 107,
  /** Custom: `data` is a Deezer genre id */
  GENRE_ALBUMS: 201,
  GENRE_ARTISTS: 202,
  /** Custom: `data` is a Last.fm tag */
  LASTFM_TAG: 203,
  /** Custom: `data` is a search query */
  SEARCH: 204,
} as const;

export type SliderTypeId = (typeof SliderType)[keyof typeof SliderType];

/** Types an admin can create */
export const customSliderTypes = [
  SliderType.GENRE_ALBUMS,
  SliderType.GENRE_ARTISTS,
  SliderType.LASTFM_TAG,
  SliderType.SEARCH,
] as const;

export interface DiscoverSlider {
  id: number;
  type: number;
  title: string | null;
  data: string | null;
  enabled: boolean;
  isBuiltIn: boolean;
  order: number;
}

export interface DiscoverGenre {
  id: number;
  name: string;
  image: string | null;
}

export interface LastfmTag {
  name: string;
}

export interface DiscoverRegion {
  code: string;
  name: string;
}

export type DiscoverArtists = BaseSearchResult<ArtistSummary>;
export type DiscoverAlbums = BaseSearchResult<AlbumSummary>;
export type DiscoverMixed = BaseSearchResult<SearchResult>;
/** Similar artists say whose requests they are based on. */
export type SimilarArtists = DiscoverArtists & {
  basedOn: { id: string; name: string } | null;
};
