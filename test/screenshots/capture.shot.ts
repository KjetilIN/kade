import { execFileSync } from 'node:child_process'
import { browser } from '@wdio/globals'
import { navigateToScreen, type Screen } from '../support/navigation.js'

// Not a behavioral spec: navigates to $SCREEN and grabs the whole Xvfb screen
// to $SHOT_OUT. Run via wdio.screenshot.conf.ts (see scripts/ui-screenshots.sh).
describe('screenshot capture', () => {
    it(`captures ${process.env.SCREEN}`, async () => {
        const screen = process.env.SCREEN as Screen
        const out = process.env.SHOT_OUT
        if (!screen || !out) throw new Error('SCREEN and SHOT_OUT must be set')

        await navigateToScreen(screen)
        // Headless rendering is timing-sensitive; give the webview time to paint.
        await browser.pause(1500)
        execFileSync('import', ['-window', 'root', out])
    })
})
