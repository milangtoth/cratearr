// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/interfaces/api/discoverInterfaces.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
export interface GenreSliderItem {
    id: number;
    name: string;
    backdrops: string[];
}
export interface WatchlistItem {
    id: number;
    ratingKey: string;
    tmdbId: number;
    mediaType: 'movie' | 'tv';
    title: string;
}
export interface WatchlistResponse {
    page: number;
    totalPages: number;
    totalResults: number;
    results: WatchlistItem[];
}
