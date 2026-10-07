import { expect, browser, $, $$ } from '@wdio/globals'
import { Key } from 'webdriverio'
import { openSavedProject } from '../support/open-project.js'

const connectedPill = () => $('nav [title="Connected"]')
const outputArea = () => $('.output-scroll')
const sqlEditor = () => $('#sql-editor')
const runButton = () => $('aria/Run query')
const agentModeButton = () => $('#mode-pill').$('button=Agent')
const sqlModeButton = () => $('#mode-pill').$('button=SQL')

async function runQuery(sql: string) {
    await sqlEditor().setValue(sql)
    await runButton().click()
}

describe('project page (connected database)', () => {
    it('connects to the seeded project and shows the Connected status', async () => {
        await openSavedProject('E2E Connected Project')

        await expect(connectedPill()).toBeDisplayed()
        await expect(connectedPill()).toHaveText(expect.stringContaining('kade'))
        await expect(outputArea()).toHaveText(
            expect.stringContaining('Run a SQL query to see results.'))
    })

    it('runs a SQL query and renders a results table with row-count/timing stats', async () => {
        await runQuery('SELECT id, email FROM customers ORDER BY id LIMIT 3')

        await expect($('.output-scroll table')).toBeDisplayed()
        await expect($('.output-scroll thead')).toHaveText(expect.stringContaining('email'))
        await expect($$('.output-scroll tbody tr')).toBeElementsArrayOfSize({ gte: 1 })
        await expect(outputArea()).toHaveText(expect.stringContaining('LATEST QUERY'))
        await expect(outputArea()).toHaveText(expect.stringMatching(/\d+ rows? · \d+ms/))
    })

    it('shows a query failure message for invalid SQL', async () => {
        await runQuery('SELECT * FROM does_not_exist_table')

        await expect(outputArea()).toHaveText(expect.stringContaining('Query failed:'))
    })

    it('shows the "agent mode not implemented" message for the agent model', async () => {
        await agentModeButton().click()
        await $('input[placeholder="Ask a follow-up…"]').setValue('does this work?')
        await runButton().click()

        await expect(outputArea()).toHaveText(expect.stringContaining('Agent mode is not implemented yet.'))

        // Restore SQL mode so later tests in this file see the editor, not the
        // single-line Agent input.
        await sqlModeButton().click()
    })

    it('submits the SQL editor with Cmd/Ctrl+Enter instead of plain Enter', async () => {
        await sqlEditor().click()
        await sqlEditor().setValue('SELECT 1')
        // Key.Ctrl is WebdriverIO's cross-platform modifier (Command on macOS,
        // Control elsewhere) — matches the component's `meta() || ctrl()` check.
        await browser.keys([Key.Ctrl, Key.Enter])

        await expect(outputArea()).toHaveText(expect.stringContaining('LATEST QUERY · SELECT 1'))
    })
})
