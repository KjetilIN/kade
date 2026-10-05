import { expect, $ } from '@wdio/globals'
import { fillConnection, openNewProjectDialog, testDb } from '../support/create-project.js'

describe('Create New Project dialog (invalid port)', () => {
    it('warns via toast when an invalid port falls back to the default', async () => {
        await openNewProjectDialog()
        await $('#project-name').setValue('E2E Invalid Port Warning')
        // "99999" fails u16 parse. A non-numeric value like "abc" cannot be used
        // here: the input is type=number, so the webview sanitizes it to empty,
        // which is the deliberate (non-warning) default path.
        await fillConnection(testDb.host, '99999', testDb.username, testDb.password)

        await $('button=Test connection').click()

        // The warning fires synchronously on click, before the connection resolves,
        // and the toast auto-dismisses after 5s — so assert the toast FIRST.
        await expect($('span*=using default port 5432')).toBeDisplayed()

        // The fallback must actually work: port 5432 reaches the real database.
        await expect($('span[aria-label="Connected"]')).toBeDisplayed()
        await expect($('button=Create project')).toBeEnabled()

        // Finish by creating the project rather than clicking "×": the toast card
        // has its own "×" button, so $('button=×') would be ambiguous while a
        // toast is visible.
        await $('button=Create project').click()
        await expect($('nav*=E2E Invalid Port Warning')).toBeExisting()
    })
})
