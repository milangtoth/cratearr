// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/models/Person.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { TmdbPersonCreditCast, TmdbPersonCreditCrew, TmdbPersonDetails } from '@server/api/themoviedb/interfaces';
import type Media from '@server/entity/Media';
export interface PersonDetails {
    id: number;
    name: string;
    birthday: string;
    deathday: string;
    knownForDepartment: string;
    alsoKnownAs?: string[];
    gender: number;
    biography: string;
    popularity: number;
    placeOfBirth?: string;
    profilePath?: string;
    adult: boolean;
    imdbId?: string;
    homepage?: string;
}
export interface PersonCredit {
    id: number;
    originalLanguage: string;
    episodeCount: number;
    overview: string;
    originCountry: string[];
    originalName: string;
    voteCount: number;
    name: string;
    mediaType?: string;
    popularity: number;
    creditId: string;
    backdropPath?: string;
    firstAirDate: string;
    voteAverage: number;
    genreIds?: number[];
    posterPath?: string;
    originalTitle: string;
    video?: boolean;
    title: string;
    adult: boolean;
    releaseDate: string;
    mediaInfo?: Media;
}
export interface PersonCreditCast extends PersonCredit {
    character: string;
}
export interface PersonCreditCrew extends PersonCredit {
    department: string;
    job: string;
}
export interface CombinedCredit {
    id: number;
    cast: PersonCreditCast[];
    crew: PersonCreditCrew[];
}
export declare const mapPersonDetails: (person: TmdbPersonDetails) => PersonDetails;
export declare const mapCastCredits: (cast: TmdbPersonCreditCast, media?: Media) => PersonCreditCast;
export declare const mapCrewCredits: (crew: TmdbPersonCreditCrew, media?: Media) => PersonCreditCrew;
