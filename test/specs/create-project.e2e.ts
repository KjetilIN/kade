import { expect, $, $$ } from '@wdio/globals'

const testDb = {
    host: process.env.TEST_DB_HOST ?? '127.0.0.1',
    port: String(process.env.TEST_DB_PORT ?? 5432),
    username: process.env.TEST_DB_USER ?? 'kade',
    password: process.env.TEST_DB_PASSWORD ?? 'kade_dev_password',
    database: process.env.TEST_DB_NAME ?? 'kade',
}

async function openNewProjectDialog() {
    await $('button*=New project').click()
}

async function fillConnection(
    host: string,
    port: string,
    username: string,
    password: string,
    database = '',
) {
    await $('#db-host').setValue(host)
    await $('#db-port').setValue(port)
    await $('#db-username').setValue(username)
    await $('#db-password').setValue(password)
    if (database) {
        await $('#db-database').setValue(database)
    }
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

    it('blocks Test connection with a toast for an invalid port', async () => {
        await openNewProjectDialog()
        await fillConnection(testDb.host, '99999', testDb.username, testDb.password)

        await $('button=Test connection').click()

        const toast = $('span*=Invalid port')
        await expect(toast).toBeDisplayed()
        await expect($('span[aria-label="Not tested"]')).toBeDisplayed()

        // Same dismissal order as the missing-fields test above.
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
        await expect($('button=Connect')).toBeDisabled()

        await $('button=×').click()
    })

    it('closes the dialog without creating a project when Cancel is clicked', async () => {
        await openNewProjectDialog()
        await $('#project-name').setValue('E2E Cancelled Project')

        await $('button=Cancel').click()
        await expect($('.fixed.inset-0.z-50')).not.toExist()

        await $('button*=Open project').click()
        await expect($('button*=E2E Cancelled Project')).not.toExist()
        await $('button=×').click()
    })

    // Must run last: it navigates away to the Workspace page, and this app has
    // no in-UI way back to the home screen within the same session (see the
    // `ui-testing` skill), so no later test in this file can reach the home
    // screen's New/Open project buttons again.
    it('tests a real connection and creates the project', async () => {
        await openNewProjectDialog()
        await $('#project-name').setValue('E2E Created Project')
        await fillConnection(testDb.host, testDb.port, testDb.username, testDb.password, testDb.database)

        await $('button=Test connection').click()
        const connected = $('span[aria-label="Connected"]')
        await expect(connected).toBeDisplayed()
        await expect(connected).toHaveText(/Connected in \d+ms/)
        await expect($('button=Connect')).toBeEnabled()

        await $('button=Connect').click()

        await expect($('nav*=E2E Created Project')).toBeExisting()
        await expect($('nav [title="Connected"]')).toBeDisplayed()
    })
})
