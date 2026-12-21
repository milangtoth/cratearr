// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/Watchlist.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import { MediaType } from '@server/constants/media';
import Media from '@server/entity/Media';
import { User } from '@server/entity/User';
import type { WatchlistItem } from '@server/interfaces/api/discoverInterfaces';
import type { ZodNumber, ZodOptional, ZodString } from 'zod';
export declare class DuplicateWatchlistRequestError extends Error {
}
export declare class NotFoundError extends Error {
    constructor(message?: string);
}
export declare class Watchlist implements WatchlistItem {
    id: number;
    ratingKey: string;
    mediaType: MediaType;
    title: string;
    tmdbId: number;
    requestedBy: User;
    media: Media;
    createdAt: Date;
    updatedAt: Date;
    constructor(init?: Partial<Watchlist>);
    static createWatchlist({ watchlistRequest, user, }: {
        watchlistRequest: {
            mediaType: MediaType;
            ratingKey?: ZodOptional<ZodString>['_output'];
            title?: ZodOptional<ZodString>['_output'];
            tmdbId: ZodNumber['_output'];
        };
        user: User;
    }): Promise<Watchlist>;
    static deleteWatchlist(tmdbId: Watchlist['tmdbId'], mediaType: MediaType, user: User): Promise<Watchlist | null>;
}
