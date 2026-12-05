export class app$greeting$GreetingService {
    constructor(prefix) {
        this.prefix = prefix;
    }
    greet(user) {
        return this.prefix + ", " + user.describe() + "!";
    }
}
