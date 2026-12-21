// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/lib/serviceDefaults.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { TmdbKeyword, TmdbMovieDetails, TmdbTvDetails } from '@server/api/themoviedb/interfaces';
import { MediaType } from '@server/constants/media';
import type { DVRSettings, RadarrSettings, SonarrSettings } from '@server/lib/settings';
export type RequestOverrideValues = {
    rootFolder?: string | null;
    profileId?: number | null;
    languageProfileId?: number | null;
    tags?: number[] | null;
};
export type RuleCoverage = {
    rootFolder: boolean;
    profileId: boolean;
    tags: boolean;
};
type ServiceDefaults = {
    rootFolder: string;
    profileId: number;
    languageProfileId?: number;
    tags: number[];
};
export declare function mediaKeywords(tmdbMedia: TmdbMovieDetails | TmdbTvDetails): TmdbKeyword[];
export declare function isAnimeMedia(tmdbMedia: TmdbMovieDetails | TmdbTvDetails): boolean;
export declare function servicesFor(mediaType: MediaType): (RadarrSettings | SonarrSettings)[];
export declare function resolveService<T extends DVRSettings>(services: T[], is4k: boolean, serviceId?: number | null): {
    service?: T;
    fellBack: boolean;
};
export declare function resolveServiceDefaults(mediaType: MediaType, service: RadarrSettings | SonarrSettings, isAnime: boolean): ServiceDefaults;
export declare function stripDefaultOverrides({ mediaType, is4k, serviceId, isAnime, overrides, covered, }: {
    mediaType: MediaType;
    is4k: boolean;
    serviceId?: number | null;
    isAnime: boolean;
    overrides: RequestOverrideValues;
    covered: RuleCoverage;
}): RequestOverrideValues;
export {};
