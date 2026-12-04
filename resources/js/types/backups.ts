export type BackupFrequency = 'off' | 'daily' | 'weekly';

export interface BackupSchedule {
    frequency: BackupFrequency;
    time: string;
    weekday: number;
    timezone: string;
    keep: number;
}

export interface BackupSummary {
    id: string;
    createdAt: number;
    trigger: 'scheduled' | 'manual';
    sizeBytes: number;
    version: string;
    restorable: boolean;
    reason: string | null;
}

export interface BackupRunning {
    kind: 'backup' | 'restore';
    backupId: string | null;
    startedAt: number;
}

export interface BackupFailure {
    at: number;
    message: string;
}

export interface BackupRestoreResult {
    backupId: string;
    at: number;
    failure: string | null;
}
