import { expect, $ } from '@wdio/globals'

const testDb = {
    host: process.env.TEST_DB_HOST ?? '127.0.0.1',
    port: String(process.env.TEST_DB_PORT ?? 5432),
    username: process.env.TEST_DB_USER ?? 'kade',
    password: process.env.TEST_DB_PASSWORD ?? 'kade_dev_password',
    database: process.env.TEST_DB_NAME ?? 'kade',
}

async function fillConnection(host: string, port: string, username: string, password: string, database = '') {
    await $('#db-host').setValue(host)
    await $('#db-port').setValue(port)
    await $('#db-username').setValue(username)
    await $('#db-password').setValue(password)
    if (database) {
        await $('#db-database').setValue(database)
    }
}

// wdio.conf.ts's `before` hook makes the seeded ~/.kade/projects.json
// read-only for this spec, so the save during project creation fails.
describe('Save failure (issue #28)', () => {
    it('warns the user and keeps the in-memory project when saving fails', async () => {
        await $('button*=New project').click()
        await $('#project-name').setValue('E2E Unsaveable Project')
        await fillConnection(testDb.host, testDb.port, testDb.username, testDb.password, testDb.database)

        await $('button=Test connection').click()
        await expect($('span[aria-label="Connected"]')).toBeDisplayed()

        await $('button=Connect').click()

        // Assert the toast first: it auto-dismisses after ~5s, while the
        // nav entry persists for the rest of the session.
        const toast = $('span*=Could not save projects')
        await expect(toast).toBeDisplayed()
        await expect(toast).toHaveText(/Could not save projects to .*projects\.json/)
        // The project still exists in memory: dialog closed, project page shown.
        await expect($('nav*=E2E Unsaveable Project')).toBeExisting()
    })
})
