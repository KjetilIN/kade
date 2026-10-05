import { expect, $, $$ } from '@wdio/globals'
import { openSavedProject } from '../support/open-project.js'
import { selectByValue } from '../support/select-input.js'

const connectedDot = () => $('nav span[title="Connected"]')
const queryTab = () => $('button=Query')
const outputTab = () => $('button=Output')
const outputArea = () => $('.output-scroll')
const queryInput = () => $('input[placeholder="Ask Kade..."]')
const modelSelect = () => $('select[aria-label="Model"]')
const sendButton = () => $('aria/Send input')

async function runQuery(sql: string) {
    await queryInput().setValue(sql)
    await sendButton().click()
}

describe('project page (connected database)', () => {
    it('connects to the seeded project and shows the Connected status', async () => {
        await openSavedProject('E2E Connected Project')

        await expect(connectedDot()).toBeDisplayed()
        await expect(outputArea()).toHaveText(
            expect.stringContaining('Run a SQL query to see results.'))

        await queryTab().click()
        await expect(outputArea()).toHaveText('No query submitted yet.')
        await outputTab().click()
    })

    it('runs a SQL query and renders a results table', async () => {
        await runQuery('SELECT id, email FROM customers ORDER BY id LIMIT 3')

        await expect($('.output-scroll table')).toBeDisplayed()
        await expect($('.output-scroll thead')).toHaveText(expect.stringContaining('email'))
        await expect($$('.output-scroll tbody tr')).toBeElementsArrayOfSize({ gte: 1 })

        await queryTab().click()
        await expect(outputArea()).toHaveText('SELECT id, email FROM customers ORDER BY id LIMIT 3')
        await outputTab().click()
    })

    it('shows a query failure message for invalid SQL', async () => {
        await runQuery('SELECT * FROM does_not_exist_table')

        await expect(outputArea()).toHaveText(expect.stringContaining('Query failed:'))
    })

    it('shows the "agent mode not implemented" message for the agent model', async () => {
        await selectByValue(modelSelect(), 'agent')
        await runQuery('does this work?')

        await expect(outputArea()).toHaveText('Agent mode is not implemented yet.')
    })
})
