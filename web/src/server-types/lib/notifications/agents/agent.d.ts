// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/lib/notifications/agents/agent.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type Issue from '@server/entity/Issue';
import type IssueComment from '@server/entity/IssueComment';
import type Media from '@server/entity/Media';
import type { MediaRequest } from '@server/entity/MediaRequest';
import type { User } from '@server/entity/User';
import type { NotificationAgentConfig } from '@server/lib/settings';
import type { Notification } from '..';
export interface NotificationPayload {
    event?: string;
    subject: string;
    notifySystem: boolean;
    notifyAdmin: boolean;
    notifyUser?: User;
    media?: Media;
    image?: string;
    message?: string;
    extra?: {
        name: string;
        value: string;
    }[];
    request?: MediaRequest;
    issue?: Issue;
    comment?: IssueComment;
    pendingRequestsCount?: number;
}
export declare abstract class BaseAgent<T extends NotificationAgentConfig> {
    protected settings?: T;
    constructor(settings?: T);
    protected abstract getSettings(): T;
}
export interface NotificationAgent {
    shouldSend(): boolean;
    send(type: Notification, payload: NotificationPayload): Promise<boolean>;
}
