// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/UserSettings.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { NotificationAgentTypes } from '@server/interfaces/api/userSettingsInterfaces';
import { Notification } from '@server/lib/notifications';
import { NotificationAgentKey } from '@server/lib/settings';
import { User } from './User';
export declare const ALL_NOTIFICATIONS: number;
export declare class UserSettings {
    constructor(init?: Partial<UserSettings>);
    id: number;
    user: User;
    locale?: string;
    discoverRegion?: string;
    streamingRegion?: string;
    originalLanguage?: string;
    pgpKey?: string;
    discordIds: string[];
    pushbulletAccessToken?: string;
    pushoverApplicationToken?: string;
    pushoverUserKey?: string;
    pushoverSound?: string;
    telegramChatId?: string;
    telegramMessageThreadId?: string;
    telegramSendSilently?: boolean;
    watchlistSyncMovies?: boolean;
    watchlistSyncTv?: boolean;
    notificationTypes: Partial<NotificationAgentTypes>;
    hasNotificationType(key: NotificationAgentKey, type: Notification): boolean;
}
