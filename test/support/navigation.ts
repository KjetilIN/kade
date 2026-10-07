import { $ } from '@wdio/globals'
import { openSavedProject } from './open-project.js'

export type Screen = 'home' | 'new-connection' | 'open-project' | 'workspace'

export async function openNewProjectDialog() {
    await $('button*=New project').click()
}

export async function openOpenProjectDialog() {
    await $('button*=Open project').click()
}

/**
 * Drives a freshly launched app to the given screen. The app has no URL, CLI
 * flag or env var for jumping to a screen, so this replays the click sequence.
 * Must be called on the home screen (i.e. right after app launch).
 */
export async function navigateToScreen(screen: Screen) {
    switch (screen) {
        case 'home':
            await $('button*=New project').waitForDisplayed()
            break
        case 'new-connection':
            await openNewProjectDialog()
            await $('#project-name').waitForDisplayed()
            break
        case 'open-project':
            await openOpenProjectDialog()
            await $('button=E2E Connected Project').waitForDisplayed()
            break
        case 'workspace':
            await openSavedProject('E2E Connected Project')
            await $('nav [title="Connected"]').waitForDisplayed()
            break
    }
}
