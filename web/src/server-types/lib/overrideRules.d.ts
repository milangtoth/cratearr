// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/lib/overrideRules.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { TmdbMovieDetails, TmdbTvDetails } from '@server/api/themoviedb/interfaces';
import { MediaType } from '@server/constants/media';
import type { User } from '@server/entity/User';
import type { RuleCoverage } from '@server/lib/serviceDefaults';
export type OverrideRulesResult = {
    rootFolder: string | null;
    profileId: number | null;
    tags: number[] | null;
    covered: RuleCoverage;
};
declare function overrideRules({ mediaType, is4k, tmdbMedia, requestUser, tags, serviceId, }: {
    mediaType: MediaType;
    is4k: boolean;
    tmdbMedia: TmdbMovieDetails | TmdbTvDetails;
    requestUser: User;
    tags?: number[] | null;
    serviceId?: number | null;
}): Promise<OverrideRulesResult>;
export default overrideRules;
