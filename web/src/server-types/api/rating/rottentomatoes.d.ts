// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/api/rating/rottentomatoes.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import ExternalAPI from '@server/api/externalapi';
export interface RTRating {
    title: string;
    year: number;
    criticsRating: 'Certified Fresh' | 'Fresh' | 'Rotten';
    criticsScore: number;
    audienceRating?: 'Upright' | 'Spilled';
    audienceScore?: number;
    url: string;
}
/**
 * This is a best-effort API. The Rotten Tomatoes API is technically
 * private and getting access costs money/requires approval.
 *
 * They do, however, have a "public" api that they use to request the
 * data on their own site. We use this to get ratings for movies/tv shows.
 *
 * Unfortunately, we need to do it by searching for the movie name, so it's
 * not always accurate.
 */
declare class RottenTomatoes extends ExternalAPI {
    constructor();
    /**
     * Search the RT algolia api for the movie title
     *
     * We compare the release date to make sure its the correct
     * match. But it's not guaranteed to have results.
     *
     * @param name Movie name
     * @param year Release Year
     */
    getMovieRatings(name: string, year: number): Promise<RTRating | null>;
    getTVRatings(name: string, year?: number): Promise<RTRating | null>;
}
export default RottenTomatoes;
