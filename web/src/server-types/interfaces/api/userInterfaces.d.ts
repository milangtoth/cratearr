// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/interfaces/api/userInterfaces.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type Media from '@server/entity/Media';
import type { MediaRequest } from '@server/entity/MediaRequest';
import type { User } from '@server/entity/User';
import type { PaginatedResponse } from './common';
export interface UserResultsResponse extends PaginatedResponse {
    results: User[];
}
export interface UserRequestsResponse extends PaginatedResponse {
    results: MediaRequest[];
}
export interface QuotaStatus {
    days?: number;
    limit?: number;
    used: number;
    remaining?: number;
    restricted: boolean;
}
export interface QuotaResponse {
    movie: QuotaStatus;
    tv: QuotaStatus;
}
export interface UserWatchDataResponse {
    recentlyWatched: Media[];
    playCount: number;
}
