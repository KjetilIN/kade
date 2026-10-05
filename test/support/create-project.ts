import { $ } from '@wdio/globals'

/** Connection defaults matching docker/docker-compose.yml and CI's postgres service. */
export const testDb = {
    host: process.env.TEST_DB_HOST ?? '127.0.0.1',
    port: String(process.env.TEST_DB_PORT ?? 5432),
    username: process.env.TEST_DB_USER ?? 'kade',
    password: process.env.TEST_DB_PASSWORD ?? 'kade_dev_password',
}

/** Opens the "Create New Project" dialog from the home screen. */
export async function openNewProjectDialog() {
    await $('button*=New Project').click()
}

/** Fills the connection fields of the "Create New Project" dialog. */
export async function fillConnection(host: string, port: string, username: string, password: string) {
    await $('#db-host').setValue(host)
    await $('#db-port').setValue(port)
    await $('#db-username').setValue(username)
    await $('#db-password').setValue(password)
}
