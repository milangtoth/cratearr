// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/api/servarr/base.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import ExternalAPI from '@server/api/externalapi';
import type { AvailableCacheIds } from '@server/lib/cache';
import { type DVRSettings } from '@server/lib/settings';
export interface SystemStatus {
    version: string;
    buildTime: Date;
    isDebug: boolean;
    isProduction: boolean;
    isAdmin: boolean;
    isUserInteractive: boolean;
    startupPath: string;
    appData: string;
    osName: string;
    osVersion: string;
    isNetCore: boolean;
    isMono: boolean;
    isLinux: boolean;
    isOsx: boolean;
    isWindows: boolean;
    isDocker: boolean;
    mode: string;
    branch: string;
    authentication: string;
    sqliteVersion: string;
    migrationVersion: number;
    urlBase: string;
    runtimeVersion: string;
    runtimeName: string;
    startTime: Date;
    packageUpdateMechanism: string;
}
export interface RootFolder {
    id: number;
    path: string;
    freeSpace: number;
    totalSpace: number;
    unmappedFolders: {
        name: string;
        path: string;
    }[];
}
export interface QualityProfile {
    id: number;
    name: string;
}
interface QueueItem {
    size: number;
    title: string;
    sizeleft: number;
    timeleft: string;
    estimatedCompletionTime: string;
    status: string;
    trackedDownloadStatus: string;
    trackedDownloadState: string;
    downloadId: string;
    protocol: string;
    downloadClient: string;
    indexer: string;
    id: number;
}
export interface Tag {
    id: number;
    label: string;
}
declare class ServarrBase<QueueItemAppendT> extends ExternalAPI {
    static buildUrl(settings: DVRSettings, path?: string): string;
    protected apiName: string;
    constructor({ url, apiKey, cacheName, apiName, }: {
        url: string;
        apiKey: string;
        cacheName: AvailableCacheIds;
        apiName: string;
    });
    getSystemStatus: () => Promise<SystemStatus>;
    getProfiles: () => Promise<QualityProfile[]>;
    getRootFolders: () => Promise<RootFolder[]>;
    getQueue: () => Promise<(QueueItem & QueueItemAppendT)[]>;
    getTags: () => Promise<Tag[]>;
    createTag: ({ label }: {
        label: string;
    }) => Promise<Tag>;
    renameTag: ({ id, label, }: {
        id: number;
        label: string;
    }) => Promise<Tag>;
    refreshMonitoredDownloads(): Promise<void>;
    protected runCommand(commandName: string, options: Record<string, unknown>): Promise<void>;
}
export default ServarrBase;
