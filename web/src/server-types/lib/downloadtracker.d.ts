// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/lib/downloadtracker.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import { MediaType } from '@server/constants/media';
interface EpisodeNumberResult {
    seasonNumber: number;
    episodeNumber: number;
    absoluteEpisodeNumber: number;
    id: number;
}
export interface DownloadingItem {
    mediaType: MediaType;
    externalId: number;
    size: number;
    sizeLeft: number;
    status: string;
    timeLeft: string;
    estimatedCompletionTime: Date;
    title: string;
    downloadId: string;
    episode?: EpisodeNumberResult;
}
declare class DownloadTracker {
    private radarrServers;
    private sonarrServers;
    getMovieProgress(serverId: number, externalServiceId: number): DownloadingItem[];
    getSeriesProgress(serverId: number, externalServiceId: number): DownloadingItem[];
    resetDownloadTracker(): Promise<void>;
    updateDownloads(): void;
    private updateRadarrDownloads;
    private updateSonarrDownloads;
}
declare const downloadTracker: DownloadTracker;
export default downloadTracker;
