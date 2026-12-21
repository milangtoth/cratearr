// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/api/pushover.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import ExternalAPI from './externalapi';
export interface PushoverSound {
    name: string;
    description: string;
}
export declare const mapSounds: (sounds: {
    [name: string]: string;
}) => PushoverSound[];
declare class PushoverAPI extends ExternalAPI {
    constructor();
    getSounds(appToken: string): Promise<PushoverSound[]>;
}
export default PushoverAPI;
