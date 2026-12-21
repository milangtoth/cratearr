// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/interfaces/api/mediaInterfaces.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type Media from '@server/entity/Media';
import type { User } from '@server/entity/User';
import type { PaginatedResponse } from './common';
export interface MediaResultsResponse extends PaginatedResponse {
    results: Media[];
}
export interface MediaWatchDataResponse {
    data?: {
        users: User[];
        playCount: number;
        playCount7Days: number;
        playCount30Days: number;
    };
    data4k?: {
        users: User[];
        playCount: number;
        playCount7Days: number;
        playCount30Days: number;
    };
}
