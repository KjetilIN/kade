import { expect, $, $$ } from '@wdio/globals'

const testDb = {
    host: process.env.TEST_DB_HOST ?? '127.0.0.1',
    port: String(process.env.TEST_DB_PORT ?? 5432),
    username: process.env.TEST_DB_USER ?? 'kade',
    password: process.env.TEST_DB_PASSWORD ?? 'kade_dev_password',
}

async function openNewProjectDialog() {
    await $('button*=New Project').click()
}

async function fillConnection(host: string, port: string, username: string, password: string) {
    await $('#db-host').setValue(host)
    await $('#db-port').setValue(port)
    await $('#db-username').setValue(username)
    await $('#db-password').setValue(password)
}

describe('Create New Project dialog', () => {
    it('blocks Test connection with a toast naming missing host/username/password', async () => {
        await openNewProjectDialog()
        await $('#project-name').setValue('E2E Missing Fields')
        // host/username/password deliberately left empty

        await $('button=Test connection').click()

        const toast = $('span*=Missing required fields')
        await expect(toast).toBeDisplayed()
        await expect(toast).toHaveText(/Missing required fields: Host, Username, Password/)
        // Regression assertion: previously the click synchronously flipped the
        // status to Connecting (then Failed) and attempted a connection with
        // empty fields; with validation it must stay Not tested.
        await expect($('span[aria-label="Not tested"]')).toBeDisplayed()

        // Dismiss the toast first so the dialog close button is unambiguous
        // for the remaining tests in this file. DialogHost renders before
        // ToastHost, so the dialog's close button is the first match.
        const closeButtons = $$('button=×')
        await closeButtons[1].click()
        await closeButtons[0].click()
    })

    it('shows Connection failed and keeps Create project disabled for a bad connection', async () => {
        await openNewProjectDialog()
        await $('#project-name').setValue('E2E Should Not Be Created')
        // A reserved invalid TLD (RFC 2606) fails DNS resolution almost
        // instantly and consistently, unlike an unreachable host:port which
        // can hang for many seconds waiting on a TCP-level timeout.
        await fillConnection('nonexistent.invalid', '5432', 'kade', 'wrong')

        await $('button=Test connection').click()

        await expect($('span[aria-label="Connection failed"]')).toBeDisplayed()
        const errorMessage = $('p*=Could not connect to database')
        await expect(errorMessage).toBeDisplayed()
        await expect(errorMessage).toHaveElementClass('text-error')
        await expect($('button=Create project')).toBeDisabled()

        await $('button=×').click()
    })

    it('tests a real connection and creates the project', async () => {
        await openNewProjectDialog()
        await $('#project-name').setValue('E2E Created Project')
        await fillConnection(testDb.host, testDb.port, testDb.username, testDb.password)

        await $('button=Test connection').click()
        await expect($('span[aria-label="Connected"]')).toBeDisplayed()
        await expect($('button=Create project')).toBeEnabled()

        await $('button=Create project').click()

        await expect($('nav*=E2E Created Project')).toBeExisting()
        await expect($('nav span[title="Connected"]')).toBeDisplayed()
    })
})
