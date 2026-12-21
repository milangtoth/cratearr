// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/interfaces/api/blocklistInterfaces.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { User } from '@server/entity/User';
import type { PaginatedResponse } from '@server/interfaces/api/common';
export interface BlocklistItem {
    tmdbId: number;
    mediaType: 'movie' | 'tv';
    title?: string;
    createdAt?: Date;
    user?: User;
    blocklistedTags?: string;
}
export interface BlocklistResultsResponse extends PaginatedResponse {
    results: BlocklistItem[];
}
