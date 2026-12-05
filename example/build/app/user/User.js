export class app$user$User {
    constructor(uid, name) {
        this.uid = uid;
        this.name = name;
    }
    describe() {
        return this.name + " (uid: " + this.uid + ")";
    }
}
