// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/api/servarr/sonarr.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import ServarrBase from './base';
export interface SonarrSeason {
    seasonNumber: number;
    monitored: boolean;
    statistics?: {
        previousAiring?: string;
        episodeFileCount: number;
        episodeCount: number;
        totalEpisodeCount: number;
        sizeOnDisk: number;
        percentOfEpisodes: number;
    };
}
interface EpisodeResult {
    seriesId: number;
    episodeFileId: number;
    seasonNumber: number;
    episodeNumber: number;
    title: string;
    airDate: string;
    airDateUtc: string;
    overview: string;
    hasFile: boolean;
    monitored: boolean;
    absoluteEpisodeNumber: number;
    unverifiedSceneNumbering: boolean;
    id: number;
}
export interface SonarrSeries {
    title: string;
    sortTitle: string;
    seasonCount: number;
    status: string;
    overview: string;
    network: string;
    airTime: string;
    images: {
        coverType: string;
        url: string;
    }[];
    remotePoster: string;
    seasons: SonarrSeason[];
    year: number;
    path: string;
    profileId: number;
    languageProfileId: number;
    seasonFolder: boolean;
    monitored: boolean;
    monitorNewItems: 'all' | 'none';
    useSceneNumbering: boolean;
    runtime: number;
    tvdbId: number;
    tvRageId: number;
    tvMazeId: number;
    firstAired: string;
    lastInfoSync?: string;
    seriesType: 'standard' | 'daily' | 'anime';
    cleanTitle: string;
    imdbId: string;
    titleSlug: string;
    certification: string;
    genres: string[];
    tags: number[];
    added: string;
    ratings: {
        votes: number;
        value: number;
    };
    qualityProfileId: number;
    id?: number;
    rootFolderPath?: string;
    addOptions?: {
        ignoreEpisodesWithFiles?: boolean;
        ignoreEpisodesWithoutFiles?: boolean;
        searchForMissingEpisodes?: boolean;
    };
    statistics: {
        seasonCount: number;
        episodeFileCount: number;
        episodeCount: number;
        totalEpisodeCount: number;
        sizeOnDisk: number;
        releaseGroups: string[];
        percentOfEpisodes: number;
    };
}
export interface AddSeriesOptions {
    tvdbid: number;
    title: string;
    profileId: number;
    languageProfileId?: number;
    seasons: number[];
    seasonFolder: boolean;
    rootFolderPath: string;
    tags?: number[];
    seriesType: SonarrSeries['seriesType'];
    monitored?: boolean;
    monitorNewItems?: SonarrSeries['monitorNewItems'];
    searchNow?: boolean;
}
export interface LanguageProfile {
    id: number;
    name: string;
}
export declare class SonarrMissingSeasonsError extends Error {
    readonly series?: SonarrSeries | undefined;
    constructor(missingSeasons: number[], title: string, series?: SonarrSeries | undefined);
}
declare class SonarrAPI extends ServarrBase<{
    seriesId: number;
    episodeId: number;
    episode: EpisodeResult;
}> {
    constructor({ url, apiKey }: {
        url: string;
        apiKey: string;
    });
    getSeries(): Promise<SonarrSeries[]>;
    getLibrarySeriesByTvdbId(tvdbId: number): Promise<SonarrSeries[]>;
    getSeriesById(id: number): Promise<SonarrSeries>;
    getSeriesByTitle(title: string): Promise<SonarrSeries[]>;
    getSeriesByTvdbId(id: number): Promise<SonarrSeries>;
    addSeries(options: AddSeriesOptions): Promise<SonarrSeries>;
    getLanguageProfiles(): Promise<LanguageProfile[]>;
    searchSeries(seriesId: number): Promise<void>;
    getEpisodes(seriesId: number): Promise<EpisodeResult[]>;
    monitorEpisodes(episodeIds: number[]): Promise<void>;
    private buildSeasonList;
    removeSeries: (tvdbId: number) => Promise<void>;
    clearCache: ({ tvdbId, externalId, title, }: {
        tvdbId?: number | null;
        externalId?: number | null;
        title?: string | null;
    }) => void;
}
export default SonarrAPI;
