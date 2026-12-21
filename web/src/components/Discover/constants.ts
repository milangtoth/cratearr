import { SliderType, type DiscoverSlider } from '@app/types/discover';
import defineMessages from '@app/utils/defineMessages';
import type { IntlShape } from 'react-intl';

export const sliderTitles = defineMessages('components.Discover', {
  recentlyAdded: 'Recently Added',
  recentRequests: 'Recent Requests',
  popularAlbums: 'Popular Albums',
  popularArtists: 'Popular Artists',
  newReleases: 'New Releases',
  genres: 'Genres',
  lastfmArtists: 'Last.fm Top Artists',
  lastfmTags: 'Last.fm Top Tags',
  similarArtists: 'Because you requested {name}',
  similarArtistsPlain: 'Similar Artists',
  genreAlbums: 'Genre Albums',
  genreArtists: 'Genre Artists',
  lastfmTag: 'Last.fm Tag',
  search: 'Search',
  unknown: 'Unknown Slider',
});

/** What an admin who customizes sees where a visitor sees nothing. */
export const sliderNotes = defineMessages('components.Discover', {
  emptyEditing: 'Nothing to show. Users will not see this slider.',
  failedEditing: 'Could not load this slider. Users will not see it.',
});

const names: Record<number, keyof typeof sliderTitles> = {
  [SliderType.RECENTLY_ADDED]: 'recentlyAdded',
  [SliderType.RECENT_REQUESTS]: 'recentRequests',
  [SliderType.POPULAR_ALBUMS]: 'popularAlbums',
  [SliderType.POPULAR_ARTISTS]: 'popularArtists',
  [SliderType.NEW_RELEASES]: 'newReleases',
  [SliderType.GENRES]: 'genres',
  [SliderType.LASTFM_ARTISTS]: 'lastfmArtists',
  [SliderType.LASTFM_TAGS]: 'lastfmTags',
  [SliderType.SIMILAR_ARTISTS]: 'similarArtistsPlain',
  [SliderType.GENRE_ALBUMS]: 'genreAlbums',
  [SliderType.GENRE_ARTISTS]: 'genreArtists',
  [SliderType.LASTFM_TAG]: 'lastfmTag',
  [SliderType.SEARCH]: 'search',
};

/** What a slider is called: the admin's title, else the name of its type. */
export const sliderTitle = (
  intl: IntlShape,
  slider: Pick<DiscoverSlider, 'type' | 'title'>
): string =>
  slider.title ||
  intl.formatMessage(sliderTitles[names[slider.type] ?? 'unknown']);

/** The kind of a type, as the form shows it. */
export const sliderTypeName = (intl: IntlShape, type: number): string =>
  intl.formatMessage(sliderTitles[names[type] ?? 'unknown']);
