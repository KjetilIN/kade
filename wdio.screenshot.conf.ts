import { config as base } from './wdio.conf.js'

// Same app/driver setup as the E2E suite, but runs only the screenshot
// capture and lets KADE_BIN point at a binary built from another checkout.
export const config: WebdriverIO.Config = {
    ...base,
    specs: ['./test/screenshots/capture.shot.ts'],
    capabilities: [{
        browserName: 'dioxus',
        'dioxus:options': {
            application: process.env.KADE_BIN ?? 'target/debug/kade',
        },
    }],
}
