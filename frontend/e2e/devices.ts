import { devices } from '@playwright/test';

/** Desktop and phone profiles shared by the e2e projects and the capture spec. */
export const DESKTOP = { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } };
export const MOBILE = { ...devices['Pixel 7'], viewport: { width: 412, height: 915 }, deviceScaleFactor: 2 };

export const DEVICES = { desktop: DESKTOP, mobile: MOBILE } as const;
export type DeviceName = keyof typeof DEVICES;
