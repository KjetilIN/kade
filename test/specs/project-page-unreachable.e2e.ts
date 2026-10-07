import { expect, $ } from '@wdio/globals'
import { openSavedProject } from '../support/open-project.js'

describe('project page (unreachable database)', () => {
    it('stays Disconnected and reports a query failure', async () => {
        await openSavedProject('E2E Unreachable Project')

        await expect($('nav [title="Disconnected"]')).toBeDisplayed()

        await $('#sql-editor').setValue('SELECT 1')
        await $('aria/Run query').click()

        await expect($('.output-scroll')).toHaveText(expect.stringContaining('Query failed:'))
        // Still disconnected afterwards — the failed query must not have been
        // mistaken for a successful (re)connection.
        await expect($('nav [title="Disconnected"]')).toBeDisplayed()
    })
})
