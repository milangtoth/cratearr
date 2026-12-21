// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/Issue.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { IssueType } from '@server/constants/issue';
import { IssueStatus } from '@server/constants/issue';
import IssueComment from './IssueComment';
import Media from './Media';
import { User } from './User';
declare class Issue {
    id: number;
    issueType: IssueType;
    status: IssueStatus;
    problemSeason: number;
    problemEpisode: number;
    media: Media;
    createdBy: User;
    modifiedBy?: User;
    comments: IssueComment[];
    createdAt: Date;
    updatedAt: Date;
    sortComments(): void;
    constructor(init?: Partial<Issue>);
}
export default Issue;
