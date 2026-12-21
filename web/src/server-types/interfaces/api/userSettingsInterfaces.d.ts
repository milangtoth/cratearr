// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/interfaces/api/userSettingsInterfaces.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { NotificationAgentKey } from '@server/lib/settings';
export interface UserSettingsGeneralResponse {
    username?: string;
    email?: string;
    locale?: string;
    discoverRegion?: string;
    streamingRegion?: string;
    originalLanguage?: string;
    movieQuotaLimit?: number;
    movieQuotaDays?: number;
    tvQuotaLimit?: number;
    tvQuotaDays?: number;
    globalMovieQuotaDays?: number;
    globalMovieQuotaLimit?: number;
    globalTvQuotaLimit?: number;
    globalTvQuotaDays?: number;
    watchlistSyncMovies?: boolean;
    watchlistSyncTv?: boolean;
}
export type NotificationAgentTypes = Record<NotificationAgentKey, number>;
export interface UserSettingsNotificationsResponse {
    emailEnabled?: boolean;
    pgpKey?: string;
    discordEnabled?: boolean;
    discordEnabledTypes?: number;
    discordIds?: string[];
    pushbulletAccessToken?: string;
    pushoverApplicationToken?: string;
    pushoverUserKey?: string;
    pushoverSound?: string;
    telegramEnabled?: boolean;
    telegramBotUsername?: string;
    telegramChatId?: string;
    telegramMessageThreadId?: string;
    telegramSendSilently?: boolean;
    webPushEnabled?: boolean;
    notificationTypes: Partial<NotificationAgentTypes>;
}
