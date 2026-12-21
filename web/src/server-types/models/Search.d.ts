// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/models/Search.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { TmdbCollectionResult, TmdbMovieDetails, TmdbMovieResult, TmdbPersonDetails, TmdbPersonResult, TmdbTvDetails, TmdbTvResult } from '@server/api/themoviedb/interfaces';
import type Media from '@server/entity/Media';
export type MediaType = 'tv' | 'movie' | 'person' | 'collection';
interface SearchResult {
    id: number;
    mediaType: MediaType;
    popularity: number;
    posterPath?: string;
    backdropPath?: string;
    voteCount: number;
    voteAverage: number;
    genreIds: number[];
    overview: string;
    originalLanguage: string;
    mediaInfo?: Media;
}
export interface MovieResult extends SearchResult {
    mediaType: 'movie';
    title: string;
    originalTitle: string;
    releaseDate: string;
    adult: boolean;
    video: boolean;
    mediaInfo?: Media;
}
export interface TvResult extends SearchResult {
    mediaType: 'tv';
    name: string;
    originalName: string;
    originCountry: string[];
    firstAirDate: string;
}
export interface CollectionResult {
    id: number;
    mediaType: 'collection';
    title: string;
    originalTitle: string;
    adult: boolean;
    posterPath?: string;
    backdropPath?: string;
    overview: string;
    originalLanguage: string;
}
export interface PersonResult {
    id: number;
    name: string;
    popularity: number;
    profilePath?: string;
    adult: boolean;
    mediaType: 'person';
    knownFor: (MovieResult | TvResult)[];
}
export type Results = MovieResult | TvResult | PersonResult | CollectionResult;
export declare const mapMovieResult: (movieResult: TmdbMovieResult, media?: Media) => MovieResult;
export declare const mapTvResult: (tvResult: TmdbTvResult, media?: Media) => TvResult;
export declare const mapCollectionResult: (collectionResult: TmdbCollectionResult) => CollectionResult;
export declare const mapPersonResult: (personResult: TmdbPersonResult) => PersonResult;
export declare const mapSearchResults: (results: (TmdbMovieResult | TmdbTvResult | TmdbPersonResult | TmdbCollectionResult)[], media?: Media[]) => Results[];
export declare const mapMovieDetailsToResult: (movieDetails: TmdbMovieDetails) => TmdbMovieResult;
export declare const mapTvDetailsToResult: (tvDetails: TmdbTvDetails) => TmdbTvResult;
export declare const mapPersonDetailsToResult: (personDetails: TmdbPersonDetails) => TmdbPersonResult;
export {};
