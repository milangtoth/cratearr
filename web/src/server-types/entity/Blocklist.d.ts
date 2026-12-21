// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/Blocklist.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import { type MediaType } from '@server/constants/media';
import Media from '@server/entity/Media';
import { User } from '@server/entity/User';
import type { BlocklistItem } from '@server/interfaces/api/blocklistInterfaces';
import type { EntityManager } from 'typeorm';
import type { ZodNumber, ZodOptional, ZodString } from 'zod';
export declare class Blocklist implements BlocklistItem {
    id: number;
    mediaType: MediaType;
    title?: string;
    tmdbId: number;
    user?: User;
    media: Media;
    blocklistedTags?: string;
    createdAt: Date;
    constructor(init?: Partial<Blocklist>);
    static addToBlocklist({ blocklistRequest, }: {
        blocklistRequest: {
            mediaType: MediaType;
            title?: ZodOptional<ZodString>['_output'];
            tmdbId: ZodNumber['_output'];
            blocklistedTags?: string;
        };
    }, entityManager?: EntityManager): Promise<void>;
}
