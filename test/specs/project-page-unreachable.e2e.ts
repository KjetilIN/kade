import { expect, $ } from '@wdio/globals'
import { openSavedProject } from '../support/open-project.js'

describe('project page (unreachable database)', () => {
    it('stays Disconnected and reports a query failure', async () => {
        await openSavedProject('E2E Unreachable Project')

        await expect($('nav span[title="Disconnected"]')).toBeDisplayed()

        await $('input[placeholder="Ask Kade..."]').setValue('SELECT 1')
        await $('aria/Send input').click()

        await expect($('.output-scroll')).toHaveText(expect.stringContaining('Query failed:'))
        // Still disconnected afterwards — the failed query must not have been
        // mistaken for a successful (re)connection.
        await expect($('nav span[title="Disconnected"]')).toBeDisplayed()
    })
})
