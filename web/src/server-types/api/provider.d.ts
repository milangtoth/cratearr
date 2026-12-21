// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/api/provider.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { TmdbSeasonWithEpisodes, TmdbTvDetails } from '@server/api/themoviedb/interfaces';
export interface TvShowProvider {
    getTvShow({ tvId, language, }: {
        tvId: number;
        language?: string;
    }): Promise<TmdbTvDetails>;
    getTvSeason({ tvId, seasonNumber, language, }: {
        tvId: number;
        seasonNumber: number;
        language?: string;
    }): Promise<TmdbSeasonWithEpisodes>;
    getShowByTvdbId({ tvdbId, language, }: {
        tvdbId: number;
        language?: string;
    }): Promise<TmdbTvDetails>;
}
