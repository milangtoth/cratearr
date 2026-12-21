// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/models/Movie.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { TmdbMovieDetails, TmdbMovieReleaseResult, TmdbProductionCompany } from '@server/api/themoviedb/interfaces';
import type Media from '@server/entity/Media';
import type { Cast, Crew, ExternalIds, Genre, Keyword, ProductionCompany, WatchProviders } from './common';
export interface Video {
    url?: string;
    site: 'YouTube';
    key: string;
    name: string;
    size: number;
    type: 'Clip' | 'Teaser' | 'Trailer' | 'Featurette' | 'Opening Credits' | 'Behind the Scenes' | 'Bloopers';
}
export interface MovieDetails {
    id: number;
    imdbId?: string;
    adult: boolean;
    backdropPath?: string;
    budget: number;
    genres: Genre[];
    homepage?: string;
    originalLanguage: string;
    originalTitle: string;
    overview?: string;
    popularity: number;
    relatedVideos?: Video[];
    posterPath?: string;
    productionCompanies: ProductionCompany[];
    productionCountries: {
        iso_3166_1: string;
        name: string;
    }[];
    releaseDate: string;
    releases: TmdbMovieReleaseResult;
    revenue: number;
    runtime?: number;
    spokenLanguages: {
        iso_639_1: string;
        name: string;
    }[];
    status: string;
    tagline?: string;
    title: string;
    video: boolean;
    voteAverage: number;
    voteCount: number;
    credits: {
        cast: Cast[];
        crew: Crew[];
    };
    collection?: {
        id: number;
        name: string;
        posterPath?: string;
        backdropPath?: string;
    };
    mediaInfo?: Media;
    externalIds: ExternalIds;
    mediaUrl?: string;
    watchProviders?: WatchProviders[];
    keywords: Keyword[];
    onUserWatchlist?: boolean;
}
export declare const mapProductionCompany: (company: TmdbProductionCompany) => ProductionCompany;
export declare const mapMovieDetails: (movie: TmdbMovieDetails, media?: Media, userWatchlist?: boolean) => MovieDetails;
