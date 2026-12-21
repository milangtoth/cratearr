// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/models/common.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { TmdbAggregateCreditCast, TmdbCreditCast, TmdbCreditCrew, TmdbExternalIds, TmdbVideoResult, TmdbWatchProviderDetails, TmdbWatchProviders } from '@server/api/themoviedb/interfaces';
import type { Video } from '@server/models/Movie';
export interface ProductionCompany {
    id: number;
    logoPath?: string;
    originCountry: string;
    name: string;
    description?: string;
    headquarters?: string;
    homepage?: string;
}
export interface TvNetwork {
    id: number;
    logoPath?: string;
    originCountry?: string;
    name: string;
    headquarters?: string;
    homepage?: string;
}
export interface Keyword {
    id: number;
    name: string;
}
export interface Genre {
    id: number;
    name: string;
}
export interface Cast {
    id: number;
    castId: number;
    character: string;
    creditId: string;
    gender?: number;
    name: string;
    order: number;
    profilePath?: string;
}
export interface Crew {
    id: number;
    creditId: string;
    department: string;
    gender?: number;
    job: string;
    name: string;
    profilePath?: string;
}
export interface ExternalIds {
    imdbId?: string;
    freebaseMid?: string;
    freebaseId?: string;
    tvdbId?: number;
    tvrageId?: string;
    facebookId?: string;
    instagramId?: string;
    twitterId?: string;
}
export interface WatchProviders {
    iso_3166_1: string;
    link?: string;
    buy?: WatchProviderDetails[];
    flatrate?: WatchProviderDetails[];
}
export interface WatchProviderDetails {
    displayPriority?: number;
    logoPath?: string;
    id: number;
    name: string;
}
export declare const mapCast: (person: TmdbCreditCast) => Cast;
export declare const mapAggregateCast: (person: TmdbAggregateCreditCast) => Cast;
export declare const mapCrew: (person: TmdbCreditCrew) => Crew;
export declare const mapExternalIds: (eids: TmdbExternalIds) => ExternalIds;
export declare const mapVideos: (videoResult: TmdbVideoResult) => Video[];
export declare const mapWatchProviders: (watchProvidersResult: {
    [iso_3166_1: string]: TmdbWatchProviders;
}) => WatchProviders[];
export declare const mapWatchProviderDetails: (watchProviderDetails: TmdbWatchProviderDetails[]) => WatchProviderDetails[];
