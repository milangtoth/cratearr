// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/api/themoviedb/index.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import ExternalAPI from '@server/api/externalapi';
import type { TvShowProvider } from '@server/api/provider';
import type { TmdbCollection, TmdbCompanySearchResponse, TmdbExternalIdResponse, TmdbGenre, TmdbKeyword, TmdbKeywordSearchResponse, TmdbLanguage, TmdbMovieDetails, TmdbNetwork, TmdbPersonCombinedCredits, TmdbPersonDetails, TmdbProductionCompany, TmdbRegion, TmdbSearchMovieResponse, TmdbSearchMultiResponse, TmdbSearchTvResponse, TmdbSeasonWithEpisodes, TmdbTvDetails, TmdbTvScanDetails, TmdbUpcomingMoviesResponse, TmdbWatchProviderDetails, TmdbWatchProviderRegion } from './interfaces';
interface SearchOptions {
    query: string;
    page?: number;
    includeAdult?: boolean;
    language?: string;
}
interface SingleSearchOptions extends SearchOptions {
    year?: number;
}
export declare const MovieSortOptionsIterable: readonly ["popularity.desc", "popularity.asc", "vote_average.desc", "vote_average.asc", "vote_count.desc", "vote_count.asc", "release_date.desc", "release_date.asc", "revenue.desc", "revenue.asc", "primary_release_date.desc", "primary_release_date.asc", "original_title.desc", "original_title.asc"];
export declare const TvSortOptionsIterable: readonly ["popularity.desc", "popularity.asc", "vote_average.desc", "vote_average.asc", "vote_count.desc", "vote_count.asc", "first_air_date.desc", "first_air_date.asc", "original_name.desc", "original_name.asc"];
export type MovieSortOptions = (typeof MovieSortOptionsIterable)[number];
export type TvSortOptions = (typeof TvSortOptionsIterable)[number];
export type SortOptions = MovieSortOptions | TvSortOptions;
export interface TmdbCertificationResponse {
    certifications: {
        [country: string]: {
            certification: string;
            meaning?: string;
            order?: number;
        }[];
    };
}
interface DiscoverMovieOptions {
    page?: number;
    includeAdult?: boolean;
    includeVideo?: boolean;
    language?: string;
    primaryReleaseDateGte?: string;
    primaryReleaseDateLte?: string;
    withRuntimeGte?: string;
    withRuntimeLte?: string;
    voteAverageGte?: string;
    voteAverageLte?: string;
    voteCountGte?: string;
    voteCountLte?: string;
    originalLanguage?: string;
    genre?: string;
    studio?: string;
    keywords?: string;
    excludeKeywords?: string;
    sortBy?: MovieSortOptions;
    watchRegion?: string;
    watchProviders?: string;
    certification?: string;
    certificationGte?: string;
    certificationLte?: string;
    certificationCountry?: string;
}
interface DiscoverTvOptions {
    page?: number;
    language?: string;
    firstAirDateGte?: string;
    firstAirDateLte?: string;
    withRuntimeGte?: string;
    withRuntimeLte?: string;
    voteAverageGte?: string;
    voteAverageLte?: string;
    voteCountGte?: string;
    voteCountLte?: string;
    includeEmptyReleaseDate?: boolean;
    originalLanguage?: string;
    genre?: string;
    network?: number;
    keywords?: string;
    excludeKeywords?: string;
    sortBy?: TvSortOptions;
    watchRegion?: string;
    watchProviders?: string;
    withStatus?: string;
    certification?: string;
    certificationGte?: string;
    certificationLte?: string;
    certificationCountry?: string;
}
type ExternalIdLookup = {
    externalId: string;
    type: 'imdb';
    language?: string;
} | {
    externalId: number;
    type: 'tvdb';
    language?: string;
};
declare class TheMovieDb extends ExternalAPI implements TvShowProvider {
    private scanCache;
    private locale;
    private discoverRegion?;
    private originalLanguage?;
    constructor({ discoverRegion, originalLanguage, }?: {
        discoverRegion?: string;
        originalLanguage?: string;
    });
    searchMulti: ({ query, page, includeAdult, language, }: SearchOptions) => Promise<TmdbSearchMultiResponse>;
    searchMovies: ({ query, page, includeAdult, language, year, }: SingleSearchOptions) => Promise<TmdbSearchMovieResponse>;
    searchTvShows: ({ query, page, includeAdult, language, year, }: SingleSearchOptions) => Promise<TmdbSearchTvResponse>;
    getPerson: ({ personId, language, }: {
        personId: number;
        language?: string;
    }) => Promise<TmdbPersonDetails>;
    getPersonCombinedCredits: ({ personId, language, }: {
        personId: number;
        language?: string;
    }) => Promise<TmdbPersonCombinedCredits>;
    getMovie: ({ movieId, language, }: {
        movieId: number;
        language?: string;
    }) => Promise<TmdbMovieDetails>;
    private getTvShowDetails;
    getTvShow: ({ tvId, language, }: {
        tvId: number;
        language?: string;
    }) => Promise<TmdbTvDetails>;
    getTvShowForScan: ({ tvId, language, }: {
        tvId: number;
        language?: string;
    }) => Promise<TmdbTvScanDetails>;
    getTvSeason: ({ tvId, seasonNumber, language, }: {
        tvId: number;
        seasonNumber: number;
        language?: string;
    }) => Promise<TmdbSeasonWithEpisodes>;
    getMovieRecommendations({ movieId, page, language, }: {
        movieId: number;
        page?: number;
        language?: string;
    }): Promise<TmdbSearchMovieResponse>;
    getMovieSimilar({ movieId, page, language, }: {
        movieId: number;
        page?: number;
        language?: string;
    }): Promise<TmdbSearchMovieResponse>;
    getMoviesByKeyword({ keywordId, page, language, }: {
        keywordId: number;
        page?: number;
        language?: string;
    }): Promise<TmdbSearchMovieResponse>;
    getTvRecommendations({ tvId, page, language, }: {
        tvId: number;
        page?: number;
        language?: string;
    }): Promise<TmdbSearchTvResponse>;
    getTvSimilar({ tvId, page, language, }: {
        tvId: number;
        page?: number;
        language?: string;
    }): Promise<TmdbSearchTvResponse>;
    getDiscoverMovies: ({ sortBy, page, includeAdult, includeVideo, language, primaryReleaseDateGte, primaryReleaseDateLte, originalLanguage, genre, studio, keywords, excludeKeywords, withRuntimeGte, withRuntimeLte, voteAverageGte, voteAverageLte, voteCountGte, voteCountLte, watchProviders, watchRegion, certification, certificationGte, certificationLte, certificationCountry, }?: DiscoverMovieOptions) => Promise<TmdbSearchMovieResponse>;
    getDiscoverTv: ({ sortBy, page, language, firstAirDateGte, firstAirDateLte, includeEmptyReleaseDate, originalLanguage, genre, network, keywords, excludeKeywords, withRuntimeGte, withRuntimeLte, voteAverageGte, voteAverageLte, voteCountGte, voteCountLte, watchProviders, watchRegion, withStatus, certification, certificationGte, certificationLte, certificationCountry, }?: DiscoverTvOptions) => Promise<TmdbSearchTvResponse>;
    getUpcomingMovies: ({ page, language, }: {
        page: number;
        language: string;
    }) => Promise<TmdbUpcomingMoviesResponse>;
    getAllTrending: ({ page, timeWindow, language, }?: {
        page?: number;
        timeWindow?: 'day' | 'week';
        language?: string;
    }) => Promise<TmdbSearchMultiResponse>;
    getMovieTrending: ({ page, timeWindow, language, }?: {
        page?: number;
        timeWindow?: 'day' | 'week';
        language?: string;
    }) => Promise<TmdbSearchMovieResponse>;
    getTvTrending: ({ page, timeWindow, language, }?: {
        page?: number;
        timeWindow?: 'day' | 'week';
        language?: string;
    }) => Promise<TmdbSearchTvResponse>;
    getByExternalId(lookup: ExternalIdLookup): Promise<TmdbExternalIdResponse>;
    getByExternalIdForScan(lookup: ExternalIdLookup): Promise<TmdbExternalIdResponse>;
    private findByExternalId;
    resolveImdbIdForScan({ imdbId, }: {
        imdbId: string;
    }): Promise<number>;
    private assertMovieExistsForScan;
    private resolveTvdbId;
    getShowByTvdbId({ tvdbId, language, }: {
        tvdbId: number;
        language?: string;
    }): Promise<TmdbTvDetails>;
    getShowByTvdbIdForScan({ tvdbId, language, }: {
        tvdbId: number;
        language?: string;
    }): Promise<TmdbTvScanDetails>;
    getCollection({ collectionId, language, }: {
        collectionId: number;
        language?: string;
    }): Promise<TmdbCollection>;
    getRegions(): Promise<TmdbRegion[]>;
    getLanguages(): Promise<TmdbLanguage[]>;
    getStudio(studioId: number): Promise<TmdbProductionCompany>;
    getNetwork(networkId: number): Promise<TmdbNetwork>;
    getMovieGenres({ language, }?: {
        language?: string;
    }): Promise<TmdbGenre[]>;
    getTvGenres({ language, }?: {
        language?: string;
    }): Promise<TmdbGenre[]>;
    getMovieCertifications: () => Promise<TmdbCertificationResponse>;
    getTvCertifications: () => Promise<TmdbCertificationResponse>;
    getKeywordDetails({ keywordId, }: {
        keywordId: number;
    }): Promise<TmdbKeyword | null>;
    searchKeyword({ query, page, }: {
        query: string;
        page?: number;
    }): Promise<TmdbKeywordSearchResponse>;
    searchCompany({ query, page, }: {
        query: string;
        page?: number;
    }): Promise<TmdbCompanySearchResponse>;
    getAvailableWatchProviderRegions({ language, }: {
        language?: string;
    }): Promise<TmdbWatchProviderRegion[]>;
    getMovieWatchProviders({ language, watchRegion, }: {
        language?: string;
        watchRegion: string;
    }): Promise<TmdbWatchProviderDetails[]>;
    getTvWatchProviders({ language, watchRegion, }: {
        language?: string;
        watchRegion: string;
    }): Promise<TmdbWatchProviderDetails[]>;
}
export default TheMovieDb;
