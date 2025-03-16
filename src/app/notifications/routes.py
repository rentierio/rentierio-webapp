from flask import Blueprint, render_template, redirect, url_for, request, flash, jsonify
from flask_login import current_user, login_required
from app.models import Notification, User, db, Corridors, Taps
from app.notifications.forms import NotificationForm
from app.decorators import admin_required
import json

notifications_bp = Blueprint('notifications', __name__)


@notifications_bp.route('/')
@login_required
def notifications_home():
    all_notifications = Notification.query.all()
    user_notifications = [
        n for n in all_notifications if current_user.id in json.loads(n.recipients)]
    return render_template('notifications/list.html', notifications=user_notifications)


@notifications_bp.route('/delete/<int:notification_id>', methods=['POST'])
@login_required
def delete_notification(notification_id):
    notification = Notification.query.get_or_404(notification_id)
    recipients = json.loads(notification.recipients)
    if current_user.id in recipients:
        recipients.remove(current_user.id)
        notification.recipients = json.dumps(recipients)
        db.session.commit()
        return '', 204
    return '', 403


@notifications_bp.route('/resolve/<int:notification_id>', methods=['POST'])
@login_required
def resolve_notification(notification_id):
    notification = Notification.query.get_or_404(notification_id)
    action = request.json.get('action')
    # Zpracování akce zde
    if action == 'resolve':
        db.session.delete(notification)
    else:
        recipients = json.loads(notification.recipients)
        if current_user.id in recipients:
            recipients.remove(current_user.id)
            notification.recipients = json.dumps(recipients)
    db.session.commit()
    return '', 204


@notifications_bp.route('/clear_all', methods=['POST'])
@login_required
def clear_all_notifications():
    notifications = Notification.query.filter(
        Notification.recipients.contains(f'"{current_user.id}"')).all()
    for notification in notifications:
        recipients = json.loads(notification.recipients)
        if current_user.id in recipients:
            recipients.remove(current_user.id)
            if not recipients:
                db.session.delete(notification)
            else:
                notification.recipients = json.dumps(recipients)
    db.session.commit()
    return '', 204


@notifications_bp.route('/action/<int:notification_id>', methods=['POST'])
@login_required
def notification_action(notification_id):
    notification = Notification.query.get_or_404(notification_id)
    action = request.json.get('action')

    if action:
        # Zde implementujte logiku pro různé akce
        # Například pokud akce vyřeší problém, můžete odstranit notifikaci
        if action == "Vyřešit":
            db.session.delete(notification)
            db.session.commit()

            # refresh page
            return jsonify({'success': True}), 200
        elif action == "Smazat":
            # check if sender is current user or current user is admin or controlor
            if current_user.id == notification.sender_id or current_user.has_role('admin') or current_user.has_role('controlor'):
                db.session.delete(notification)
                db.session.commit()

                return jsonify({'success': True}), 200
            else:
                flash('Nemáte oprávnění smazat tuto notifikaci.', 'danger')
                return jsonify({'success': False}), 403
        
        elif action == "Dodat":
            # add taps to corridor according to notification
            corridor_id, quantity, typ = parse_data_from_notification(notification)
            user = current_user.id

            # send sender of notification confirmation
            notification_text = f'Dodávka {quantity} pásků typu {typ} byla přidána do koridoru {corridor_id} uživatelem {current_user.username}.'
            notification_respond = Notification(
                text=notification_text,
                sender_id=current_user.id,
                recipients=json.dumps([notification.sender_id])
            )
            db.session.add(notification_respond)
            db.session.commit()

            db.session.delete(notification)
            db.session.commit()

            new_entry = Taps(corridor=corridor_id, user=user, pocet_pasek=quantity, typ=typ)
            db.session.add(new_entry)
            db.session.commit()
            return jsonify({'success': True}), 200
    return jsonify({'success': False}), 400

def parse_data_from_notification(notification):
    data = notification.text.split()
    corridor_id = data[2]
    quantity = data[7]
    typ = data[12]
    return corridor_id, quantity, typ


@notifications_bp.route('/get_notifications', methods=['GET'])
@login_required
def get_notifications():
    user_id = current_user.id
    notifications = Notification.all_msgs_by_recipient(user_id)
    notifications_list = [{
        'id': n.id,
        'text': n.text,
        'sender': User.query.get(n.sender_id).username,
        'timestamp': n.timestamp.strftime('%Y-%m-%d %H:%M:%S'),
        'actions': json.loads(n.actions)
    } for n in notifications]
    return jsonify(notifications_list)


@notifications_bp.route('/request_delivery', methods=['POST'])
@login_required
def request_delivery():
    data = request.get_json()
    quantity = data.get('quantity')
    typ = data.get('typ')
    corridor_id = data.get('corridor_id')

    if not quantity or not typ or not corridor_id:
            return jsonify({'success': False, 'message': 'Missing required fields.'}), 400

    notification_text = f'<strong> Koridor {corridor_id} </strong> potřebuje dodávku <strong> {quantity} </strong> pásků typu <strong> {typ} </strong>.'

    # recipients all controlors and admins
    recipients = [u.id for u in User.query.all() if u.has_role('admin') or u.has_role('controlor')]
    # add sendet to recipients if not already there
    if current_user.id not in recipients:
        recipients.append(current_user.id)
    # add responsible user for corridor if not already there
    corridor = Corridors.query.get(corridor_id)
    if corridor and corridor.corridor_responsible_user_id not in recipients:
        recipients.append(corridor.corridor_responsible_user_id)

    notification = Notification(
        text=notification_text,
        sender_id=current_user.id,
        recipients=json.dumps(recipients),
        actions=json.dumps(['Dodat', 'Smazat']) # add more actions if needed
    )
    db.session.add(notification)
    db.session.commit()


    return '', 204


@notifications_bp.route('/send_notification', methods=['GET', 'POST'])
@admin_required
def admin_send_notification():
    form = NotificationForm()
    if form.validate_on_submit():
        message = form.message.data

        users = User.query.all()
        user_ids = [user.id for user in users]
        notification = Notification(
            text=message,
            sender_id=current_user.id,
            recipients=json.dumps(user_ids),
            actions=json.dumps(["Smazat"]))
        db.session.add(notification)
        db.session.commit()

        flash('Broadcast notification sent successfully!', 'success')
        return redirect(url_for('admin.dashboard'))

    return render_template('admin/send_notification.html', form=form)
