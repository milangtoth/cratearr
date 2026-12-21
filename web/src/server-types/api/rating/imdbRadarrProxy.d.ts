// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/api/rating/imdbRadarrProxy.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import ExternalAPI from '@server/api/externalapi';
export interface IMDBRating {
    title: string;
    url: string;
    criticsScore: number;
    criticsScoreCount: number;
}
/**
 * This is a best-effort API. The IMDB API is technically
 * private and getting access costs money/requires approval.
 *
 * Radarr hosts a public proxy that's in use by all Radarr instances.
 */
declare class IMDBRadarrProxy extends ExternalAPI {
    constructor();
    /**
     * Ask the Radarr IMDB Proxy for the movie
     *
     * @param IMDBid Id of IMDB movie
     */
    getMovieRatings(IMDBid: string): Promise<IMDBRating | null>;
}
export default IMDBRadarrProxy;
