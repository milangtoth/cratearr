// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/MediaRequest.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { TmdbTvSeasonResult } from '@server/api/themoviedb/interfaces';
import { MediaRequestStatus, MediaType } from '@server/constants/media';
import type { MediaRequestBody } from '@server/interfaces/api/requestInterfaces';
import { Notification } from '@server/lib/notifications';
import Media from './Media';
import SeasonRequest from './SeasonRequest';
import { User } from './User';
export declare class RequestPermissionError extends Error {
}
export declare class QuotaRestrictedError extends Error {
}
export declare class DuplicateMediaRequestError extends Error {
}
export declare class NoSeasonsAvailableError extends Error {
}
export declare class BlocklistedMediaError extends Error {
}
type MediaRequestOptions = {
    isAutoRequest?: boolean;
};
export declare class MediaRequest {
    static request(requestBody: MediaRequestBody, user: User, options?: MediaRequestOptions): Promise<MediaRequest>;
    private static createRequest;
    static filterSeasonsWithEpisodes(seasonNumbers: number[], tmdbSeasons: TmdbTvSeasonResult[]): number[];
    id: number;
    status: MediaRequestStatus;
    media: Media;
    requestedBy: User;
    modifiedBy?: User;
    createdAt: Date;
    updatedAt: Date;
    type: MediaType;
    seasonCount: number;
    seasons: SeasonRequest[];
    is4k: boolean;
    serverId?: number | null;
    profileId?: number | null;
    rootFolder?: string | null;
    languageProfileId?: number | null;
    tags?: number[] | null;
    isAutoRequest: boolean;
    ignoreQuota: boolean;
    constructor(init?: Partial<MediaRequest>);
    notifyNewRequest(): Promise<void>;
    /**
     * Notification for approval
     *
     * We only check on AfterUpdate as to not trigger this for
     * auto approved content
     */
    notifyApprovedOrDeclined(autoApproved?: boolean): Promise<void>;
    autoapprovalNotification(): Promise<void>;
    private sortSeasons;
    static sendNotification(entity: MediaRequest, media: Media, type: Notification): Promise<void>;
}
export default MediaRequest;
