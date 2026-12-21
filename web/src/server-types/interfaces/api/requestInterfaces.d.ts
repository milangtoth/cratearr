// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/interfaces/api/requestInterfaces.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { MediaType } from '@server/constants/media';
import type { MediaRequest } from '@server/entity/MediaRequest';
import type { NonFunctionProperties, PaginatedResponse } from './common';
export interface RequestResultsResponse extends PaginatedResponse {
    results: (NonFunctionProperties<MediaRequest> & {
        profileName?: string;
        canRemove?: boolean;
    })[];
    serviceErrors: {
        radarr: {
            id: number;
            name: string;
        }[];
        sonarr: {
            id: number;
            name: string;
        }[];
    };
}
export type MediaRequestBody = {
    mediaType: MediaType;
    mediaId: number;
    tvdbId?: number;
    seasons?: number[] | 'all';
    is4k?: boolean;
    serverId?: number;
    profileId?: number;
    profileName?: string;
    rootFolder?: string;
    languageProfileId?: number;
    userId?: number;
    tags?: number[];
    ignoreQuota?: boolean;
};
