// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/IssueComment.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import Issue from './Issue';
import { User } from './User';
declare class IssueComment {
    id: number;
    user: User;
    issue: Issue;
    message: string;
    createdAt: Date;
    updatedAt: Date;
    constructor(init?: Partial<IssueComment>);
}
export default IssueComment;
