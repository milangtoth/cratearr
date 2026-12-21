// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/lib/notifications/index.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { User } from '@server/entity/User';
import { Permission } from '@server/lib/permissions';
import type { NotificationAgent, NotificationPayload } from './agents/agent';
export declare enum Notification {
    NONE = 0,
    MEDIA_PENDING = 2,
    MEDIA_APPROVED = 4,
    MEDIA_AVAILABLE = 8,
    MEDIA_FAILED = 16,
    TEST_NOTIFICATION = 32,
    MEDIA_DECLINED = 64,
    MEDIA_AUTO_APPROVED = 128,
    ISSUE_CREATED = 256,
    ISSUE_COMMENT = 512,
    ISSUE_RESOLVED = 1024,
    ISSUE_REOPENED = 2048,
    MEDIA_AUTO_REQUESTED = 4096
}
export declare const hasNotificationType: (types: Notification | Notification[], value: number) => boolean;
export declare const getAdminPermission: (type: Notification) => Permission;
export declare const shouldSendAdminNotification: (type: Notification, user: User, payload: NotificationPayload) => boolean;
declare class NotificationManager {
    private activeAgents;
    registerAgents: (agents: NotificationAgent[]) => void;
    sendNotification(type: Notification, payload: NotificationPayload): void;
}
declare const notificationManager: NotificationManager;
export default notificationManager;
